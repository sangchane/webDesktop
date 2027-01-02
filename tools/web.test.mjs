// 웹앱 화면 시험 (T7) — 실제 브라우저(Playwright Chromium)로 웹앱을 열고, 가짜 에이전트(허브 WS) + 가짜 호스트 화면(다른 탭의
// RTCPeerConnection·캔버스 영상)으로 기기 추가 → 목록 → 원격 화면 → 입력 → 이어받기 → 끊기를 끝까지 돈다.
// 실행: node --test tools/web.test.mjs   (trunk build --release 를 먼저 돌린다)
// 안 보는 것: 실제 에이전트(str0m·H.264 — T9), TURN 중계(가짜 자격이라 — T10 C7), 입력 지연 짝짓기(D-08 은 단위 시험).
import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { execSync, execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir, homedir } from 'node:os';
import { join, delimiter } from 'node:path';
import { chromium } from 'playwright';
import { ROOT, APP, api, jwt, hub, agentKey, enrollBody, connectAgent, until, startStack, stopStack } from './stack.mjs';

const UI_CHECK =
  process.env.UI_CHECK ?? join(homedir(), '.claude/plugins/cache/sangchane/dev/1.19.0/skills/ui/scripts/ui-check.mjs');
const OUT = mkdtempSync(join(tmpdir(), 'webdesktop-web-'));
const HID = { enter: 0x28, esc: 0x29, ctrl: 0xe0, c: 0x06 };

let browser, host, desk, phone, agent, deviceId;
const toAgent = []; // 에이전트가 받은 메시지
const pageErrors = [];
let cancelledAt = 0; // 첫 화면 전에 취소한 때
const stats = []; // 뷰어가 보낸 session.viewer_stats
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function eventually(fn, what, ms = 15000) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await fn();
    if (v) return v;
    if (Date.now() > end) throw new Error(`기다림 초과: ${what}`);
    await sleep(100);
  }
}

const send = (m) => agent.ws.send(JSON.stringify(m));
const inputs = (page, sid) => host.evaluate((sid) => window.sessions[sid]?.inputs ?? [], sid);
const sessionOf = (n) => toAgent.filter((m) => m.t === 'session.start')[n]?.session_id;

/** 가짜 호스트 — 세션마다 RTCPeerConnection 하나, 캔버스를 영상으로 보내고 input 채널을 모은다. */
async function startHost() {
  host = await browser.newPage();
  await host.exposeFunction('hostCandidate', (sid, candidate) => relay(sid, candidate));
  await host.evaluate(() => {
    window.sessions = {};
    window.answer = async (sid, sdp) => {
      const pc = new RTCPeerConnection();
      const s = (window.sessions[sid] = { pc, inputs: [] });
      pc.ondatachannel = (e) => {
        if (e.channel.label === 'input') e.channel.onmessage = (m) => s.inputs.push(JSON.parse(m.data));
        else s.control = e.channel;
      };
      pc.onicecandidate = (e) => e.candidate?.candidate && window.hostCandidate(sid, e.candidate.candidate);
      const c = Object.assign(document.createElement('canvas'), { width: 640, height: 360 });
      const g = c.getContext('2d');
      s.timer = setInterval(() => {
        g.fillStyle = `hsl(${(Date.now() / 10) % 360} 50% 40%)`;
        g.fillRect(0, 0, 640, 360);
      }, 33);
      const stream = c.captureStream(30);
      await pc.setRemoteDescription({ type: 'offer', sdp });
      s.track = stream.getVideoTracks()[0];
      // dark: 연결은 되지만 화면을 못 찍는 호스트 — 영상 줄만 열고 그림은 보내지 않는다.
      if (window.dark) pc.getTransceivers()[0].direction = 'sendonly';
      else pc.addTrack(s.track, stream);
      await pc.setLocalDescription(await pc.createAnswer());
      return pc.localDescription.sdp;
    };
    window.addCandidate = (sid, candidate) => window.sessions[sid]?.pc.addIceCandidate({ candidate, sdpMLineIndex: 0 });
  });
}

// 호스트 후보는 나오는 대로 보낸다 — answer 보다 먼저 가도 뷰어가 모아 두었다가 넣어야 한다(DL-16 리뷰).
const relay = (sid, candidate) => send({ t: 'signal.candidate', session_id: sid, candidate });

/** 가짜 에이전트의 받기 고리 — 신호를 가짜 호스트 탭에 잇는다. */
function wireAgent() {
  agent.ws.addEventListener('message', async (e) => {
    if (typeof e.data !== 'string' || !e.data.startsWith('{')) return;
    const m = JSON.parse(e.data);
    toAgent.push(m);
    if (m.t === 'signal.offer') {
      const sdp = await host.evaluate(([sid, sdp]) => window.answer(sid, sdp), [m.session_id, m.sdp]);
      send({ t: 'signal.answer', session_id: m.session_id, sdp });
    } else if (m.t === 'signal.candidate') {
      await host.evaluate(([sid, c]) => window.addCandidate(sid, c), [m.session_id, m.candidate]);
    }
  });
}

async function viewerPage(opts) {
  const ctx = await browser.newContext({ extraHTTPHeaders: { 'cf-access-jwt-assertion': jwt() }, ...opts });
  const page = await ctx.newPage();
  page.on('pageerror', (e) => {
    pageErrors.push(e.message);
    console.log('웹앱 오류:', e.message);
  });
  page.on('websocket', (ws) =>
    ws.on('framesent', (f) => {
      try {
        const m = JSON.parse(f.payload);
        if (m.t === 'session.viewer_stats') stats.push(m);
      } catch {}
    }),
  );
  page.setDefaultTimeout(10000);
  await page.goto(APP + '/');
  return page;
}

/** 무대 위쪽에 붙은 PC 그림의 자리(영상 요소의 빈 띠 뺌, 확대 반영). */
const picture = (page) =>
  page.evaluate(() => {
    const v = document.querySelector('video');
    const r = v.getBoundingClientRect();
    const k = Math.min(r.width / v.videoWidth, r.height / v.videoHeight);
    const [width, height] = [v.videoWidth * k, v.videoHeight * k];
    return { x: r.left + (r.width - width) / 2, y: r.top, width, height };
  });
const dock = (page, name) => page.locator('.dock').getByRole('button', { name });

/** 지금 화면을 스크립트 없는 HTML 로 떠서 ui-check 에 준다. */
async function snapshot(page, name) {
  const html = (await page.content()).replace(/<script[\s\S]*?<\/script>/g, '').replace(/<link[^>]+(modulepreload|preload)[^>]*>/g, '');
  const f = join(OUT, `${name}.html`);
  writeFileSync(f, html);
  return f;
}

before(async () => {
  execSync('trunk build --release', {
    cwd: join(ROOT, 'crates/web'),
    stdio: 'ignore',
    env: { ...process.env, PATH: `${join(homedir(), '.cargo', 'bin')}${delimiter}${process.env.PATH}` },
  });
  await startStack();
  // 같은 브라우저의 두 탭이 mDNS 이름 없이 바로 붙게.
  browser = await chromium.launch({ args: ['--disable-features=WebRtcHideLocalIpsWithMdns'] });
  await startHost();
});

after(async () => {
  agent?.ws.close();
  await browser?.close();
  stopStack();
});

test('빈 목록 → 기기 추가 화면에 코드·설치 링크', async () => {
  desk = await viewerPage({ viewport: { width: 1440, height: 900 } });
  await desk.getByText('아직 기기가 없습니다').waitFor();
  await snapshot(desk, 'list-empty');
  await desk.getByLabel('기기 추가').click();
  const code = await desk.locator('[data-code]').getAttribute('data-code', { timeout: 15000 });
  assert.match(code, /^[2-9A-HJ-NP-Z]{8}$/);
  assert.match(await desk.locator('.link-text').innerText(), /\/agent\/install\/windows\?t=/);
  await desk.getByText(/분 \d+초 남음/).waitFor();
  await snapshot(desk, 'add');
  // 새 PC: 화면의 코드로 등록하고 서명 WS 로 붙는다.
  const key = agentKey();
  const r = await hub('/agent/enroll', { method: 'POST', body: enrollBody(code, key.pub) });
  assert.equal(r.status, 201, JSON.stringify(r.body));
  deviceId = r.body.device_id;
  agent = await connectAgent(deviceId, key);
  wireAgent();
});

test('새 PC 가 붙으면 목록으로 돌아가 「켜짐」', async () => {
  await desk.getByText('집 PC: 추가했습니다').waitFor({ timeout: 15000 });
  await desk.locator(`[data-device="${deviceId}"]`).getByText('Windows').waitFor();
  assert.ok(await desk.locator(`[data-open="${deviceId}"]`).isEnabled(), '화면 열기를 누를 수 있다');
  await snapshot(desk, 'list');
  // PC 첫 화면은 스크롤 없이 한 화면에 — 큰 그림 아래 패널까지 보인다.
  const panel = await desk.locator('.panel').boundingBox();
  assert.ok(panel.y + panel.height <= 900, `패널이 창 아래로 넘침: ${JSON.stringify(panel)}`);
  await desk.screenshot({ path: join(OUT, 'home-1440.png') });
});

test('기기를 누르면 영상이 나오고 첫 프레임·경로를 허브로 보낸다', async () => {
  await desk.locator(`[data-open="${deviceId}"]`).click();
  await desk.locator('.status').waitFor({ state: 'detached', timeout: 20000 });
  assert.ok((await desk.locator('video').evaluate((v) => v.videoWidth)) > 0, '영상 크기');
  await desk.getByText('직접 연결').waitFor();
  const s = await eventually(() => stats.find((m) => m.click_to_first_frame_ms > 0 && m.path === 'direct'), '계측');
  assert.equal(s.session_id, sessionOf(0));
  console.log(`첫 프레임 ${s.click_to_first_frame_ms}ms (로컬)`);
  // 마우스 PC: 도구는 위 막대 한 줄뿐이고 나머지는 모두 PC 화면. 손가락 설정뿐인 「더 보기」는 없다.
  const stage = await desk.locator('.stage').boundingBox();
  assert.deepEqual([stage.y, stage.height, stage.width], [48, 852, 1440]);
  assert.ok(!(await dock(desk, '더 보기').isVisible()));
  const bar = await Promise.all((await desk.locator('.who, .mods .key, .dock .dk:visible, .end').all()).map((b) => b.boundingBox()));
  assert.equal(bar.length, 11);
  let right = 0;
  for (const r of bar.sort((a, b) => a.x - b.x)) {
    assert.ok(r.x >= right && r.x + r.width <= 1440 && r.y >= 0 && r.y + r.height <= 48, `막대에서 겹치거나 벗어남: ${JSON.stringify(r)}`);
    right = r.x + r.width;
  }
  // 판은 도구 아래로 열리고 무대 크기는 그대로.
  await dock(desk, '단축키').click();
  const sheet = await desk.locator('.sheet').boundingBox();
  assert.ok(sheet.y >= 48 && sheet.y < 72 && sheet.x + sheet.width <= 1440, JSON.stringify(sheet));
  assert.deepEqual(await desk.locator('.stage').boundingBox(), stage);
  await desk.screenshot({ path: join(OUT, 'remote-1440.png') });
  await dock(desk, '단축키').click();
});

test('마우스·글자·한글·Enter·특수키 막대가 input 채널로 간다', async () => {
  const sid = sessionOf(0);
  const box = await picture(desk);
  await desk.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  const clicks = await eventually(async () => {
    const v = await inputs(desk, sid);
    return v.some((i) => i.t === 'mouse_button' && !i.down) && v;
  }, '클릭');
  const mv = clicks.filter((i) => i.t === 'mouse_move').at(-1);
  assert.ok(Math.abs(mv.x - 0.5) < 0.01 && Math.abs(mv.y - 0.5) < 0.01, JSON.stringify(mv));
  assert.deepEqual(
    clicks.filter((i) => i.t === 'mouse_button').map((i) => [i.button, i.down]),
    [['left', true], ['left', false]],
  );

  await desk.keyboard.type('ab');
  await desk.keyboard.insertText('안녕하세요 원격 테스트');
  await desk.keyboard.press('Enter');
  await desk.getByRole('button', { name: 'Esc' }).click();
  await desk.getByRole('button', { name: 'Ctrl' }).click();
  await desk.keyboard.type('c');
  const v = await eventually(async () => {
    const v = await inputs(desk, sid);
    return v.filter((i) => i.t === 'key').length >= 8 && v;
  }, '키');
  assert.equal(v.filter((i) => i.t === 'text').map((i) => i.text).join(''), 'ab안녕하세요 원격 테스트');
  assert.deepEqual(
    v.filter((i) => i.t === 'key').map((i) => [i.hid_usage, i.down]),
    [
      [HID.enter, true], [HID.enter, false],
      [HID.esc, true], [HID.esc, false],
      [HID.ctrl, true], [HID.c, true], [HID.c, false], [HID.ctrl, false],
    ],
  );
  const seqs = v.map((i) => i.seq);
  assert.deepEqual(seqs, [...seqs].sort((a, b) => a - b), '순번이 늘어난다');
});

test('폰에서 열면 앞 화면에 이어받기 안내, 폰의 탭은 가운데 클릭', async () => {
  phone = await viewerPage({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  await phone.locator(`[data-open="${deviceId}"]`).tap();
  await desk.getByText('다른 기기에서 이 화면을 열었습니다').waitFor({ timeout: 15000 });
  assert.ok(toAgent.some((m) => m.t === 'session.end' && m.session_id === sessionOf(0) && m.reason === 'taken_over'));
  await phone.locator('.status').waitFor({ state: 'detached', timeout: 20000 });
  await phone.getByText('여기를 터치패드로 쓰세요').waitFor();
  // PC 화면은 위에 붙고, 그 아래 빈 곳도 터치패드다.
  const box = await phone.locator('.stage').boundingBox();
  await phone.touchscreen.tap(box.x + box.width / 2, box.y + box.height - 40);
  const v = await eventually(async () => {
    const v = await inputs(phone, sessionOf(1));
    return v.some((i) => i.t === 'mouse_button' && !i.down) && v;
  }, '탭');
  assert.deepEqual(
    v.map((i) => (i.t === 'mouse_button' ? [i.button, i.down] : i.t === 'mouse_move' ? [i.x, i.y] : i.t)),
    [[0.5, 0.5], ['left', true], ['left', false]],
  );
  await phone.locator('.cursor').waitFor();
  await phone.locator('.hint').waitFor({ state: 'detached' });
  const end = await phone.getByRole('button', { name: '끊기' }).boundingBox();
  assert.ok(end.x + end.width <= 390, `끊기 버튼이 화면 밖: ${JSON.stringify(end)}`);
  await phone.screenshot({ path: join(OUT, 'remote-390.png') });
});

/** 호스트가 받은 text·Backspace 를 메모장처럼 다시 쳐 본 글. */
function replay(v) {
  let out = '';
  for (const i of v) {
    if (i.t === 'text') out += i.text;
    else if (i.t === 'key' && i.hid_usage === 0x2a && i.down) out = [...out].slice(0, -1).join('');
  }
  return out;
}

test('폰 가상 키보드: 한글 문장·Ctrl+C·F5 (SC-011)', async () => {
  const sid = sessionOf(1);
  const from = (await inputs(phone, sid)).length;
  const videoBox = () => phone.locator('video').boundingBox();
  const before = await videoBox();
  await dock(phone, '자판').tap();
  const kb = phone.getByRole('group', { name: '가상 키보드' });
  await kb.waitFor();
  // 키보드는 화면 위에 덮인다 — PC 화면 크기·자리가 그대로(사용자 2026-11-24 「화면이 축소가 되네」).
  assert.deepEqual(await videoBox(), before, '키보드를 열어도 화면 크기 그대로');
  const press = (name) => kb.getByRole('button', { name, exact: true }).tap();
  await press('한글');
  // 정답지: 두벌식으로 「안녕하세요 원격 테스트」를 치는 자모 순서.
  for (const k of [...'ㅇㅏㄴㄴㅕㅇㅎㅏㅅㅔㅇㅛ', '띄어쓰기', ...'ㅇㅜㅓㄴㄱㅕㄱ', '띄어쓰기', ...'ㅌㅔㅅㅡㅌㅡ']) await press(k);
  const typed = await eventually(async () => {
    const v = (await inputs(phone, sid)).slice(from);
    return replay(v) === '안녕하세요 원격 테스트' && v;
  }, '한글 문장', 5000).catch(async () => assert.fail(replay((await inputs(phone, sid)).slice(from))));
  assert.ok(typed);
  await phone.screenshot({ path: join(OUT, 'remote-vkbd-ko-390.png') });
  await snapshot(phone, 'remote-vkbd');

  const mark = (await inputs(phone, sid)).length;
  await phone.getByRole('button', { name: 'Ctrl' }).tap();
  await press('ㅊ'); // c 자리 — Ctrl 을 잡았으면 글자 대신 C 키
  await press('기능키');
  await press('F5');
  const keys = await eventually(async () => {
    const v = (await inputs(phone, sid)).slice(mark).filter((i) => i.t === 'key');
    return v.length >= 6 && v;
  }, '단축키');
  assert.deepEqual(
    keys.map((i) => [i.hid_usage, i.down]),
    [[HID.ctrl, true], [HID.c, true], [HID.c, false], [HID.ctrl, false], [0x3e, true], [0x3e, false]],
  );

  // 키보드를 열어도 막대·키가 폰 폭 안에 있고 누를 만한 크기다.
  for (const b of await phone.locator('.vk, .mods .key').all()) {
    const r = await b.boundingBox();
    assert.ok(r.x >= 0 && r.x + r.width <= 390 && r.height >= 34, `${await b.textContent()}: ${JSON.stringify(r)}`);
  }
  // 키보드는 무대 위에 덮이고, 특수키 막대는 무대 아래에 그대로 있다.
  const stage = await phone.locator('.stage').boundingBox();
  const vk = await kb.boundingBox();
  const bar = await phone.locator('.mods').boundingBox();
  assert.ok(vk.y >= stage.y && vk.y + vk.height <= stage.y + stage.height + 0.5, '키보드가 무대 안에 덮인다');
  assert.ok(stage.y + stage.height <= bar.y + 0.5, '막대는 무대 아래');
  await phone.screenshot({ path: join(OUT, 'remote-vkbd-390.png') });
  await dock(phone, '자판').tap();
  await kb.waitFor({ state: 'detached' });
});

test('단축키 판: Claude Code 단축키가 한 번에 간다', async () => {
  const sid = sessionOf(1);
  await dock(phone, '단축키').tap();
  const kb = phone.getByRole('group', { name: '단축키' });
  const mark = (await inputs(phone, sid)).length;
  await kb.getByRole('button', { name: '모드 (Shift+Tab)' }).tap();
  await kb.getByRole('button', { name: '되감기 (Esc 두 번)' }).tap();
  await kb.getByRole('button', { name: '줄바꿈 (Ctrl+J)' }).tap();
  await kb.getByRole('button', { name: '창 바꾸기 (Alt+Tab)' }).tap();
  const keys = await eventually(async () => {
    const v = (await inputs(phone, sid)).slice(mark).filter((i) => i.t === 'key');
    return v.length >= 16 && v;
  }, 'AI 단축키');
  assert.deepEqual(keys.map((i) => [i.hid_usage, i.down]), [
    [0xe1, true], [0x2b, true], [0x2b, false], [0xe1, false],
    [HID.esc, true], [HID.esc, false], [HID.esc, true], [HID.esc, false],
    [HID.ctrl, true], [0x0d, true], [0x0d, false], [HID.ctrl, false],
    [0xe2, true], [0x2b, true], [0x2b, false], [0xe2, false],
  ]);
  for (const b of await kb.locator('.hk').all()) {
    const r = await b.boundingBox();
    assert.ok(r.x >= 0 && r.x + r.width <= 390 && r.height >= 44, `${await b.textContent()}: ${JSON.stringify(r)}`);
  }
  await phone.screenshot({ path: join(OUT, 'remote-vkbd-ai-390.png') });
  await dock(phone, '단축키').tap();
  await kb.waitFor({ state: 'detached' });
});

test('눕힌 폰 자판: PC 화면이 절반 넘게 보이고, 글 치는 자리로 따라가고, 자판 하나로 다 친다 (DL-31)', async () => {
  const sid = sessionOf(1);
  // iPhone 16 Pro 를 눕힌 크기와 노치·아래 막대 여백.
  const cdp = await phone.context().newCDPSession(phone);
  await phone.setViewportSize({ width: 874, height: 402 });
  await cdp.send('Emulation.setSafeAreaInsetsOverride', { insets: { top: 0, left: 62, right: 62, bottom: 21 } });
  const stage = await phone.locator('.stage').boundingBox();
  // 입력 줄이 있는 맨 아래쪽을 누른 뒤 자판을 연다 — 터치패드라 커서를 먼저 끌어 내린다.
  const cursorY = async () => (await phone.locator('.cursor').boundingBox()).y;
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: 400, y: 20 }] });
  for (let y = 30; y <= 390 && (y < 50 || (await cursorY()) < 340); y += 10) await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: 400, y }] });
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  const cy = await cursorY();
  assert.ok(cy >= 340 && cy < 380, `커서가 입력 줄 높이: ${cy}`);
  await dock(phone, '자판').tap();
  const kb = phone.getByRole('group', { name: '가상 키보드' });
  await kb.waitFor();
  assert.equal(await phone.locator('.mods').isVisible(), false, '보조 키 줄은 자판 안에 들어갔다');
  const top = (await phone.locator('.sheet').boundingBox()).y;
  assert.ok(top >= 402 / 2, `PC 화면이 ${top}px 만 남음`);
  assert.deepEqual(await phone.locator('.stage').boundingBox(), stage, '무대 크기는 그대로');
  await eventually(async () => {
    const c = await phone.locator('.cursor').boundingBox();
    return c.y > 0 && c.y + c.height < top;
  }, '글 치는 자리가 자판 위로 올라온다', 3000);

  // 두 판 모두: 화면·막대 안, 높이 34 이상, 폭 40 이상, 줄 안에 빈틈·겹침 없음.
  const rail = (await phone.locator('.dock').boundingBox()).x;
  const layout = async (name) => {
    const rows = await kb.locator('.vrow').evaluateAll((v) => v.map((r) => [...r.children].map((b) => { const q = b.getBoundingClientRect(); return [q.left, q.right, q.top, q.bottom, b.scrollWidth - b.clientWidth]; })));
    assert.equal(rows.length, 5);
    for (const r of rows) {
      assert.ok(Math.abs(r[0][0] - rows[0][0][0]) < 0.5 && Math.abs(r.at(-1)[1] - rows[0].at(-1)[1]) < 0.5, `${name}: 줄 끝이 어긋남`);
      r.forEach(([l, rt, t, b, over], i) => {
        assert.ok(l >= 62 && rt <= rail && b <= 402 && b - t >= 34 && rt - l >= 40 && over <= 0, `${name}: ${[l, rt, t, b, over]}`);
        if (i) assert.ok(Math.abs(l - r[i - 1][1]) < 0.5, `${name}: 키 사이 빈틈`);
      });
    }
  };
  await kb.getByRole('button', { name: '기호·기능키' }).tap(); // 앞 시험에서 쓴 기능키 판을 기억하고 연다
  await layout('글자');
  await phone.screenshot({ path: join(OUT, 'remote-vkbd-land-ko.png') });

  const press = (name) => kb.getByRole('button', { name, exact: true }).tap();
  const mark = (await inputs(phone, sid)).length;
  for (const k of [...'ㅎㅏㄴ1', 'Shift', '!', '띄어쓰기', '/', 'Shift', '?']) await press(k);
  await press('Shift');
  await press('Tab'); // Shift+Tab
  await press('Ctrl');
  await press('ㅊ'); // Ctrl+C
  await press('위 화살표');
  await press('기호·기능키');
  await layout('기호');
  await phone.screenshot({ path: join(OUT, 'remote-vkbd-land-sym.png') });
  for (const k of ['F5', '|', 'Page Up', 'Enter']) await press(k);
  await press('기호·기능키');
  const v = await eventually(async () => {
    const v = (await inputs(phone, sid)).slice(mark);
    return v.some((i) => i.t === 'key' && i.hid_usage === HID.enter && !i.down) && v;
  }, '눕힌 자판 입력');
  assert.equal(replay(v), '한1! /?|');
  assert.deepEqual(
    v.filter((i) => i.t === 'key' && i.hid_usage !== 0x2a).map((i) => [i.hid_usage, i.down]),
    [
      [0xe1, true], [0x2b, true], [0x2b, false], [0xe1, false],
      [HID.ctrl, true], [HID.c, true], [HID.c, false], [HID.ctrl, false],
      [0x52, true], [0x52, false], [0x3e, true], [0x3e, false], [0x4b, true], [0x4b, false],
      [HID.enter, true], [HID.enter, false],
    ],
  );
  await dock(phone, '자판').tap();
  await kb.waitFor({ state: 'detached' });
  await cdp.send('Emulation.setSafeAreaInsetsOverride', { insets: {} });
  await phone.setViewportSize({ width: 390, height: 844 });
});

test('가상 키보드 → 폰 자판으로 바꿔 쳐도 호스트 글이 지워지지 않는다', async () => {
  const sid = sessionOf(1);
  const from = (await inputs(phone, sid)).length;
  await dock(phone, '자판').tap();
  const kb = phone.getByRole('group', { name: '가상 키보드' });
  await kb.getByRole('button', { name: '글자' }).tap(); // 마지막 탭(기능키)을 기억하고 연다
  await kb.getByRole('button', { name: '한글' }).tap(); // 한글로 두었던 것도 기억한다
  for (const k of 'ab') await kb.getByRole('button', { name: k, exact: true }).tap();
  await phone.locator('.dock').getByRole('button', { name: '더 보기' }).tap();
  await phone.getByRole('button', { name: /폰 자판 열기/ }).tap();
  await kb.waitFor({ state: 'detached' });
  await phone.keyboard.insertText('d');
  const v = await eventually(async () => {
    const v = (await inputs(phone, sid)).slice(from);
    return v.some((i) => i.t === 'text' && i.text === 'd') && v;
  }, '폰 자판 글');
  assert.equal(replay(v), 'abd');
});

test('폰 집기 확대 뒤 직접 터치 탭이 확대된 화면의 그 자리를 누른다', async () => {
  const sid = sessionOf(1);
  const st = await picture(phone);
  const [cx, cy] = [st.x + st.width / 2, st.y + st.height / 2];
  const cdp = await phone.context().newCDPSession(phone);
  const two = (d) => [{ x: cx - d, y: cy, id: 0 }, { x: cx + d, y: cy, id: 1 }];
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: two(20) });
  for (const d of [40, 60, 80, 100]) await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: two(d) });
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await phone.getByRole('button', { name: /배 · 원래대로/ }).waitFor();
  const scale = await phone.evaluate(() => new DOMMatrix(getComputedStyle(document.querySelector('video')).transform).a);
  assert.ok(scale > 4, `확대 ${scale}`);

  await phone.locator('.dock').getByRole('button', { name: '더 보기' }).tap();
  await phone.getByRole('button', { name: '직접 터치' }).tap();
  const mark = (await inputs(phone, sid)).length;
  const [px, py] = [cx + 30, cy + 12];
  // 기대값은 브라우저가 그린 영상 자리(getBoundingClientRect — 확대 반영)에서 따로 계산한다.
  const pic = await picture(phone);
  const want = [(px - pic.x) / pic.width, (py - pic.y) / pic.height];
  await phone.touchscreen.tap(px, py);
  const v = await eventually(async () => {
    const v = (await inputs(phone, sid)).slice(mark);
    return v.some((i) => i.t === 'mouse_button' && !i.down) && v;
  }, '직접 터치 탭');
  const mv = v.find((i) => i.t === 'mouse_move');
  assert.ok(Math.abs(mv.x - want[0]) < 0.002 && Math.abs(mv.y - want[1]) < 0.002, `${JSON.stringify(mv)} 기대 ${want}`);
  assert.ok(mv.x < 0.55, '확대를 빼고 계산하면 0.58 — 확대가 좌표에 반영됐다');
  await phone.screenshot({ path: join(OUT, 'remote-zoom-390.png') });
  await phone.getByRole('button', { name: /배 · 원래대로/ }).tap();
  await phone.getByRole('button', { name: /배 · 원래대로/ }).waitFor({ state: 'detached' });
});

test('끊기 → 에이전트에 viewer_closed, 목록으로', async () => {
  await phone.getByRole('button', { name: '끊기' }).click();
  await phone.locator(`[data-open="${deviceId}"]`).waitFor();
  await phone.locator('.pic img').waitFor(); // 마지막 화면 그림이 이 폰에 남는다
  await eventually(
    () => toAgent.some((m) => m.t === 'session.end' && m.session_id === sessionOf(1) && m.reason === 'viewer_closed'),
    'viewer_closed',
  );
});

test('맥 덮개가 닫혀 화면이 없으면 30초를 기다리지 않고 까닭을 보이고, 덮개를 열면 화면이 나온다 (DL-34)', async () => {
  const n = toAgent.filter((m) => m.t === 'session.start').length;
  const picture = (sid, why) => host.evaluate(([sid, why]) => window.sessions[sid].control.send(JSON.stringify({ t: 'picture', why })), [sid, why]);
  const told = '맥 덮개가 닫혀 있습니다. 덮개를 열어야 화면이 나옵니다';
  await host.evaluate(() => (window.dark = true));
  // 첫 화면 전에 취소한 세션 — 30초 뒤 그 세션의 시한이 앱을 멈추지 않는지는 맨 끝 시험이 본다.
  await phone.locator(`[data-open="${deviceId}"]`).click();
  await eventually(() => sessionOf(n), '취소할 세션');
  await phone.getByRole('button', { name: '취소' }).click();
  cancelledAt = Date.now();
  await phone.locator(`[data-open="${deviceId}"]`).click();
  const sid = await eventually(() => sessionOf(n + 1), '세션');
  await eventually(() => host.evaluate((sid) => window.sessions[sid]?.control?.readyState === 'open', sid), 'control 채널');
  await picture(sid, 'lid_closed');
  await phone.locator('.status').getByText(told).waitFor({ timeout: 3000 });
  await phone.screenshot({ path: join(OUT, 'lid-closed-390.png') });
  await snapshot(phone, 'lid-closed');
  // 덮개를 열었다 — 다시 누르지 않아도 이어서 나온다.
  await host.evaluate((sid) => {
    window.dark = false;
    return window.sessions[sid].pc.getSenders()[0].replaceTrack(window.sessions[sid].track);
  }, sid);
  await picture(sid, null);
  await phone.locator('.status').waitFor({ state: 'detached' });
  await phone.getByText(told).waitFor({ state: 'detached' });
  // 보던 중에 덮으면 멈춘 그림 위에 까닭이 뜬다.
  await picture(sid, 'lid_closed');
  await phone.locator('.over').getByText(told).waitFor();
  await phone.screenshot({ path: join(OUT, 'lid-closed-live-390.png') });
  await picture(sid, null);
  await phone.locator('.over').getByText(told).waitFor({ state: 'detached' });
  await phone.getByRole('button', { name: '끊기' }).click();
  await phone.locator(`[data-open="${deviceId}"]`).waitFor();
});

test('권한 요청 카드: 두 화면에 뜨고, 폰에서 허용 → 에이전트로, 끝나면 다른 화면에서도 사라짐 (FR-023)', async () => {
  const detail = 'git push --force origin main\n' + 'x'.repeat(300);
  send({ t: 'ask.new', ask_id: 'ask1', device_id: deviceId, project: 'proj', tool: 'Bash', detail, truncated: false, wait_sec: 110 });
  for (const pg of [phone, desk]) {
    const card = pg.getByRole('alertdialog');
    await card.waitFor();
    await card.getByText('집 PC').waitFor();
    await card.getByText('Claude Code, proj 폴더, Bash').waitFor();
    assert.equal(await card.locator('.ask-detail').textContent(), detail);
  }
  const box = await phone.getByRole('alertdialog').boundingBox();
  assert.ok(box.x >= 0 && box.x + box.width <= 390, `카드가 390 안: ${JSON.stringify(box)}`);
  await snapshot(phone, 'ask-phone');
  // 같은 요청이 다시 와도(ask.sync) 카드는 하나
  send({ t: 'ask.new', ask_id: 'ask1', device_id: deviceId, project: 'proj', tool: 'Bash', detail, truncated: false, wait_sec: 100 });
  await phone.getByRole('button', { name: '허용' }).click();
  await eventually(() => toAgent.find((m) => m.t === 'ask.answer' && m.ask_id === 'ask1' && m.allow === true && m.device_id === deviceId), 'ask.answer');
  await phone.getByRole('alertdialog').waitFor({ state: 'detached' });
  send({ t: 'ask.done', ask_id: 'ask1', device_id: deviceId });
  await desk.getByRole('alertdialog').waitFor({ state: 'detached' });
  assert.equal(toAgent.filter((m) => m.t === 'ask.answer').length, 1);

  // 두 요청: 앞 것을 허용하면 뒤 것이 같은 자리에 뜨지만 단추는 잠깐 잠겨 있다(두 번 누르기 방지).
  // 뒤 것은 잘린 명령 — 허용은 계속 막히고 거부만 된다.
  send({ t: 'ask.new', ask_id: 'ask2', device_id: deviceId, project: 'proj', tool: 'Bash', detail: 'ls', truncated: false, wait_sec: 110 });
  send({ t: 'ask.new', ask_id: 'ask3', device_id: deviceId, project: 'proj', tool: 'Bash', detail: 'y'.repeat(50) + '…', truncated: true, wait_sec: 110 });
  await phone.getByText('기다리는 요청 1개 더').waitFor();
  await phone.getByRole('button', { name: '허용' }).click();
  await phone.getByText('명령이 길어 다 보이지 않습니다').waitFor();
  assert.ok(await phone.getByRole('button', { name: '거부' }).isDisabled(), '새 카드의 거부는 잠깐 잠김');
  assert.ok(await phone.getByRole('button', { name: '허용' }).isDisabled(), '잘린 명령은 허용 막힘');
  await phone.getByRole('button', { name: '거부' }).click();
  await eventually(() => toAgent.find((m) => m.t === 'ask.answer' && m.ask_id === 'ask3' && m.allow === false), 'ask3 거부');
  assert.deepEqual(toAgent.filter((m) => m.t === 'ask.answer').map((m) => [m.ask_id, m.allow]), [['ask1', true], ['ask2', true], ['ask3', false]]);
  await phone.getByRole('alertdialog').waitFor({ state: 'detached' });
  for (const id of ['ask2', 'ask3']) send({ t: 'ask.done', ask_id: id, device_id: deviceId });
  await desk.getByRole('alertdialog').waitFor({ state: 'detached' });
});

test('권한 요청 「나중에」: 답은 안 가고 노란 띠로 남아, 누르면 카드가 다시 뜬다', async () => {
  const n = toAgent.filter((m) => m.t === 'ask.answer').length;
  send({ t: 'ask.new', ask_id: 'ask4', device_id: deviceId, project: 'proj', tool: 'Edit', detail: 'a.rs', truncated: false, wait_sec: 110 });
  await phone.getByText('이 파일을 고칠까요?').waitFor();
  await phone.getByRole('button', { name: '나중에' }).click();
  await phone.getByRole('alertdialog').waitFor({ state: 'detached' });
  assert.equal(await phone.locator('.shield').count(), 1, '카드가 사라진 직후의 두 번째 탭은 뒤 단추에 닿지 않는다');
  await phone.getByText('집 PC 명령, 허용할까요?').click();
  await phone.getByRole('alertdialog').waitFor();
  assert.equal(toAgent.filter((m) => m.t === 'ask.answer').length, n, '나중에는 거부가 아니다');
  send({ t: 'ask.done', ask_id: 'ask4', device_id: deviceId });
  for (const pg of [phone, desk]) await pg.getByRole('alertdialog').waitFor({ state: 'detached' });
});

test('패널: 화면을 열지 않고 누르면 에이전트로 가고, 결과가 누른 폰에만 보인다 (FR-024)', async () => {
  const started = toAgent.filter((m) => m.t === 'session.start').length;
  const last = (action) => eventually(() => toAgent.findLast((m) => m.t === 'panel.do' && m.action === action), action);
  const reply = (m, error = null, text = null) => send({ t: 'panel.done', req_id: m.req_id, device_id: deviceId, viewer_id: m.viewer_id, error, text });
  const btn = (name) => phone.getByRole('group', { name: '패널' }).getByRole('button', { name, exact: true });
  await snapshot(phone, 'home-phone');

  await btn('터미널').tap();
  await phone.locator('[data-act=terminal].busy').waitFor();
  reply(await last('terminal'));
  await phone.locator('[data-act=terminal].done').waitFor();
  await phone.locator('[data-act=terminal].done').waitFor({ state: 'detached' });

  await btn('VS Code').tap();
  reply(await last('vscode'), 'not_installed');
  await phone.getByText('집 PC: 이 앱이 설치되어 있지 않습니다').waitFor();
  assert.equal(await desk.locator('.toast').count(), 0, '다른 화면에는 안 보인다');

  // 클립보드 — 폰 글이 그대로 가고, 온 글은 폰 클립보드로.
  await phone.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: APP });
  await phone.evaluate(() => navigator.clipboard.writeText('폰 글\n둘째 줄'));
  await btn('PC에 붙여넣기').tap();
  const p = await last('paste');
  assert.equal(p.text.replace(/\r/g, ''), '폰 글\n둘째 줄');
  reply(p);
  await phone.getByText('집 PC: 붙여넣었습니다').waitFor();
  await btn('PC에서 복사').tap();
  reply(await last('copy'), null, 'PC 글');
  await phone.getByText('집 PC: 글을 여기로 복사했습니다').waitFor();
  assert.equal(await phone.evaluate(() => navigator.clipboard.readText()), 'PC 글');

  // 브라우저가 클립보드를 막으면(iOS 는 늦은 쓰기를 막는다) 글을 보이고 직접 복사·붙여넣기 하게 한다.
  await phone.evaluate(() => {
    navigator.clipboard.writeText = () => Promise.reject(new Error('막힘'));
    navigator.clipboard.readText = () => Promise.reject(new Error('막힘'));
  });
  const before = toAgent.filter((m) => m.t === 'panel.do').length;
  await btn('PC에서 복사').tap();
  await eventually(() => toAgent.filter((m) => m.t === 'panel.do').length > before, '두 번째 복사');
  reply(await last('copy'), null, '막힌 글');
  await phone.getByRole('dialog').getByText('막힌 글').waitFor();
  await phone.getByRole('button', { name: '닫기' }).tap();
  await btn('PC에 붙여넣기').tap();
  await phone.getByRole('textbox', { name: '보낼 글' }).fill('직접 넣은 글');
  await phone.getByRole('button', { name: '보내기' }).tap();
  await eventually(() => toAgent.some((m) => m.t === 'panel.do' && m.text === '직접 넣은 글'), '상자에서 보낸 글');

  // 답이 없으면(옛 에이전트) 이유를 보인다.
  await btn('시작').tap();
  await phone.getByText('집 PC: 답이 없습니다').waitFor({ timeout: 10000 });
  assert.equal(toAgent.filter((m) => m.t === 'session.start').length, started, '세션을 열지 않았다');
});

test('마우스·키보드 함께 쓰기: 둘째 컴퓨터가 있으면 놓인 쪽을 고르고, 두 에이전트에 가고, 끈다 (FR-026)', async () => {
  const { body: code } = await api('/api/enroll-codes', { method: 'POST' });
  const key = agentKey();
  const { body: r } = await hub('/agent/enroll', { method: 'POST', body: enrollBody(code.code, key.pub, '맥북') });
  const mac = await connectAgent(r.device_id, key, { ip: 'kvm-x' });
  await desk.getByRole('button', { name: '목록' }).click(); // 앞 시험에서 폰에 넘긴 화면
  const box = desk.getByLabel('마우스·키보드 함께 쓰기');
  await box.waitFor();
  assert.equal(await box.getByRole('button', { name: '끄기' }).getAttribute('aria-pressed'), 'true', '기본은 꺼짐');
  await box.getByRole('button', { name: '오른쪽' }).click();
  const l = await until(mac, (m) => m.t === 'kvm.link');
  assert.deepEqual([l.side, l.offerer], ['left', false], '맥에서 보면 PC 는 왼쪽');
  const mine = await eventually(() => toAgent.find((m) => m.t === 'kvm.link'), 'PC 에 kvm.link');
  assert.equal(mine.offerer, true);
  await box.getByText('잇는 중').waitFor();
  send({ t: 'kvm.up', link_id: l.link_id, up: true });
  await box.getByText('이어졌습니다').waitFor();
  for (const [p, name] of [[desk, 'kvm'], [phone, 'kvm-phone']]) await snapshot(p, name);
  await box.getByRole('button', { name: '끄기' }).click();
  await until(mac, (m) => m.t === 'kvm.off');
  await box.getByText('마우스 하나로').waitFor();
  mac.ws.close();
});

test('?bench=3 — 저절로 3번 열고, 앞 2번은 닫고, 마지막은 열어 둔다 (SC-002 시험)', async () => {
  const n0 = toAgent.filter((m) => m.t === 'session.start').length;
  const page = await viewerPage();
  await page.goto(APP + '/?bench=3');
  await eventually(() => sessionOf(n0 + 2), '세 번째 열기', 60000);
  await page.locator('.status').waitFor({ state: 'detached', timeout: 20000 });
  await sleep(4000); // 남은 횟수가 0 이면 3초 뒤에도 닫지 않아야 한다
  const ended = (i) => toAgent.some((m) => m.t === 'session.end' && m.session_id === sessionOf(i) && m.reason === 'viewer_closed');
  assert.deepEqual([ended(n0), ended(n0 + 1), ended(n0 + 2)], [true, true, false]);
  assert.equal(sessionOf(n0 + 3), undefined, '네 번째 열기는 없어야');
  await page.context().close();
});

test('ui-check: 빈 목록·목록·기기 추가·가상 키보드·권한 요청 카드 (1440·390)', { skip: !existsSync(UI_CHECK) && 'ui-check 없음' }, () => {
  for (const name of ['list-empty', 'list', 'home-phone', 'add', 'remote-vkbd', 'ask-phone', 'lid-closed', 'kvm', 'kvm-phone']) {
    try {
      const out = execFileSync('node', [UI_CHECK, join(OUT, `${name}.html`), '--out', join(OUT, 'shots')], { encoding: 'utf8' });
      assert.match(out, /ui-check passed/, out);
    } catch (e) {
      assert.fail(`${name}: ${e.stdout ?? e.message}`);
    }
  }
  console.log(`그림: ${OUT}`);
});

test('첫 화면 전에 취소해도 30초 뒤 웹앱이 멈추지 않는다', async () => {
  await sleep(Math.max(0, cancelledAt + 32_000 - Date.now()));
  // 화면을 나가며 영상 재생이 취소됐다는 브라우저 알림은 고장이 아니다.
  assert.deepEqual(pageErrors.filter((m) => !m.startsWith('The play() request')), []);
});
