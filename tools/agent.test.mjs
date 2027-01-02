// 에이전트 시험 (tasks T8·T9) — 실제 에이전트 실행 파일을 로컬 허브에 등록하고 목록에서 「켜짐」을 본다.
// T9: 시험 브라우저가 뷰어가 되어 이 PC 의 실제 화면(DXGI → H.264)을 받고, 입력 채널로 보낸 입력에 input.applied 가 오는지 본다.
// 주의: 에이전트는 이 PC 에 진짜 입력을 넣는다 — 시험은 호스트에 효과가 없는 키(HID 0x94, 표에 없음)만 보낸다.
// 실행: node --test tools/agent.test.mjs  (처음엔 Worker·에이전트를 빌드하느라 몇 분 걸린다)
// 맥: AGENT_PROFILE=release AGENT_TARGET_DIR=<임시 폴더> 를 앞에 붙인다 — 디버그판은 레티나 화면을 제때 압축하지 못해 비트레이트 줄에서 실패한다.
import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawn, execSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync, statSync, rmSync } from 'node:fs';
import { tmpdir, homedir } from 'node:os';
import { join, delimiter } from 'node:path';
import { chromium } from 'playwright';
import { ROOT, HUB, OFFLINE, api, open, until, startStack, stopStack } from './stack.mjs';

// AGENT_PROFILE=release 면 배포판으로 잰다(지연은 배포판 기준 — 디버그는 인코딩이 몇 배 느리다).
const PROFILE = process.env.AGENT_PROFILE === 'release' ? 'release' : 'debug';
const WIN = process.platform === 'win32';
// 맥에서 상주 에이전트가 target/release 로 돌고 있으면 AGENT_TARGET_DIR 로 다른 곳에 빌드한다 — 덮어쓰면 화면 기록 권한이 끊긴다.
const TARGET = process.env.AGENT_TARGET_DIR ?? join(ROOT, 'target');
const EXE = join(TARGET, `${PROFILE}/webdesktop-agent${WIN ? '.exe' : ''}`);
const HOME = mkdtempSync(join(tmpdir(), 'webdesktop-agent-'));
const running = [];
// 사용자 에이전트(ASK_PORT 47913)와 겹치지 않게.
const ASK_PORT = 47923;
let browser;

before(async () => {
  execSync(`cargo build -q -p agent${PROFILE === 'release' ? ' --release' : ''}`, { cwd: ROOT, stdio: 'inherit', env: { ...process.env, CARGO_TARGET_DIR: TARGET, PATH: `${join(homedir(), '.cargo', 'bin')}${delimiter}${process.env.PATH}` } });
  await startStack();
});
after(async () => {
  await browser?.close();
  for (const a of running) a.p.kill();
  stopStack();
  // KEEP_AGENT_HOME=1 이면 에이전트 로그를 남겨 둔다(지연 단계 시간 보기).
  if (process.env.KEEP_AGENT_HOME) console.log(`에이전트 폴더 ${HOME}`);
  else rmSync(HOME, { recursive: true, force: true });
});

function agent(args = []) {
  const p = spawn(EXE, args, { env: { ...process.env, WEBDESKTOP_HOME: HOME, WEBDESKTOP_HUB: HUB, WEBDESKTOP_ASK_PORT: String(ASK_PORT) }, stdio: ['pipe', 'pipe', 'pipe'] });
  const a = { p, out: '' };
  p.stdout.on('data', (d) => (a.out += d));
  p.stderr.on('data', (d) => (a.out += d));
  running.push(a);
  return a;
}

async function waitFor(what, pred, ms = 20_000) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await pred();
    if (v) return v;
    if (Date.now() > end) throw new Error(`기다림 초과: ${what}\n에이전트 출력:\n${running.map((a) => a.out).join('\n---\n')}`);
    await new Promise((r) => setTimeout(r, 300));
  }
}

const online = async () => (await api('/api/devices')).body.find((d) => d.online);

/** 새 판을 켜는 실제 길 — 맥은 넘겨받기 전에 권한과 화면을 확인한다. */
const HANDOVER = process.platform === 'darwin' ? ['--handover'] : [];
const framesOf = (page) => page.evaluate(async () => [...(await window.pc.getStats()).values()].find((x) => x.type === 'inbound-rtp')?.framesDecoded ?? 0);

let first;
let screenWorks = false;

test('코드 입력 → 등록 → 목록 켜짐 (틀린 코드는 다시 물음, 소문자·붙임표 받음)', async () => {
  const { code } = (await api('/api/enroll-codes', { method: 'POST' })).body;
  first = agent();
  await waitFor('코드 물음', () => first.out.includes('등록 코드'));
  first.p.stdin.write('nope\n');
  await waitFor('꼴 안내', () => first.out.includes('숫자·영문 8자리'));
  // 코드 글자(0·1·I·O 없음)로만 쓴 틀린 코드여야 허브까지 간다.
  first.p.stdin.write('ZZZZ2345\n');
  await waitFor('틀린 코드 안내', () => first.out.includes('코드가 맞지 않습니다'));
  first.p.stdin.write(`${code.slice(0, 4).toLowerCase()}-${code.slice(4)}\n`);
  const d = await waitFor('목록 켜짐', online);
  assert.equal(d.os, WIN ? 'windows' : 'macos');
  assert.ok(first.out.includes('등록했습니다'), first.out);
  const cfg = JSON.parse(readFileSync(join(HOME, 'config.json'), 'utf8'));
  assert.equal(cfg.device_id, d.id);
  assert.equal(cfg.hub_url, HUB);
  const key = statSync(join(HOME, 'device.key'));
  // Windows 키는 DPAPI 로 잠긴 덩어리 — 씨앗 32바이트 그대로가 아니다. 맥은 주인만 읽는 파일(0600)에 씨앗 그대로(SPEC 03).
  if (WIN) assert.ok(key.size > 100);
  else assert.equal(key.mode & 0o777, 0o600);
});

test('허브가 조용한 연결로 보고 닫으면 다시 붙어 켜짐', async () => {
  await api('/api/devices', { now: Date.now() + OFFLINE + 5_000 });
  await waitFor('다시 붙음 안내', () => first.out.includes('다시 붙습니다'));
  await waitFor('다시 켜짐', online);
});

test('다시 실행하면 코드 없이 저장한 키로 붙음, 기기는 하나', async () => {
  first.p.kill();
  await waitFor('꺼짐', async () => !(await online()));
  const again = agent();
  again.p.stdin.end();
  await waitFor('다시 켜짐', online);
  assert.ok(!again.out.includes('등록 코드'), again.out);
  assert.equal((await api('/api/devices')).body.length, 1);
});

/** 시험 브라우저로 이 PC 화면을 연다. 웹앱(session.rs)과 같은 꼴. */
async function openScreen(t, viewer_id) {
  const dev = (await api('/api/devices')).body[0];
  const tk = (await api('/api/ws-ticket', { method: 'POST', body: { viewer_id } })).body;
  const v = open(`${tk.hub_ws_url}?ticket=${tk.ticket}`);
  await v.opened;
  v.ws.send(JSON.stringify({ t: 'viewer.hello', viewer_id, proto: 1, now: Date.now() }));
  const s = (await api('/api/sessions', { method: 'POST', body: { device_id: dev.id, viewer_id } })).body;
  assert.ok(s.session_id, JSON.stringify(s));
  // 중간에 실패하거나 건너뛰어도 뷰어를 닫는다 — 남으면 뒤의 「뷰어 없음」 시험이 따라 실패한다.
  t.after(() => {
    v.ws.send(JSON.stringify({ t: 'session.end', session_id: s.session_id, reason: 'viewer_closed' }));
    v.ws.close();
  });

  browser ??= await chromium.launch();
  const page = await browser.newPage();
  await page.exposeFunction('toHub', (m) => v.ws.send(JSON.stringify(m)));
  // 웹앱(session.rs)과 같은 꼴: recvonly 영상 + input·control 채널, 뷰어가 offer. 같은 PC 라 TURN 없이 호스트 후보로.
  const offer = await page.evaluate(async (sid) => {
    const pc = (window.pc = new RTCPeerConnection());
    window.applied = [];
    pc.addTransceiver('video', { direction: 'recvonly' });
    window.input = pc.createDataChannel('input');
    pc.createDataChannel('control').onmessage = (e) => window.applied.push(JSON.parse(e.data));
    pc.onicecandidate = (e) =>
      e.candidate?.candidate && window.toHub({ t: 'signal.candidate', session_id: sid, candidate: e.candidate.candidate });
    pc.ontrack = (e) => {
      window.receiver = e.receiver;
      const el = Object.assign(document.createElement('video'), { muted: true, srcObject: new MediaStream([e.track]) });
      document.body.append(el);
      el.play();
    };
    await pc.setLocalDescription(await pc.createOffer());
    return pc.localDescription.sdp;
  }, s.session_id);
  v.ws.send(JSON.stringify({ t: 'signal.offer', session_id: s.session_id, sdp: offer }));
  const answer = await until(v, (m) => m.t === 'signal.answer', 20_000);
  await page.evaluate((sdp) => window.pc.setRemoteDescription({ type: 'answer', sdp }), answer.sdp);
  return { page, answer };
}

test('실제 화면: 뷰어 offer → 에이전트 answer → H.264 프레임, 입력 → input.applied', async (t) => {
  const { page, answer } = await openScreen(t, 'viewer-e2e');
  // 뷰어 jitter 버퍼를 최소로 — 에이전트가 playout-delay 확장을 받아 준다(지연 개선 2026-11-24).
  assert.match(answer.sdp, /playout-delay/, 'answer 에 playout-delay 확장');

  const agentLog = () => readdirSync(join(HOME, 'logs')).map((f) => readFileSync(join(HOME, 'logs', f), 'utf8')).join('');
  const video = await waitFor(
    '영상 프레임 디코딩',
    () =>
      page.evaluate(async () => {
        const r = await window.pc.getStats();
        for (const x of r.values()) {
          if (x.type === 'inbound-rtp' && x.kind === 'video' && x.framesDecoded > 0 && x.frameWidth) {
            return { w: x.frameWidth, h: x.frameHeight, codec: r.get(x.codecId)?.mimeType };
          }
        }
        return null;
      }),
    30_000,
  ).catch((e) => {
    // 화면이 잠겼거나 디스플레이가 꺼져 있으면 이 PC 에서는 캡처를 못 연다 — 실패가 아니라 건너뜀.
    if (agentLog().includes('capture.open_failed')) return null;
    throw e;
  });
  if (!video) return t.skip('이 PC 화면을 캡처하지 못함(잠김·디스플레이 꺼짐) — 에이전트 로그 capture.open_failed');
  assert.equal(video.codec, 'video/H264');
  // 그림이 실제 화면인지(검은·한 색 화면이 아닌지) — GPU 색 변환이 깨지면 여기서 걸린다. 그림 파일은 눈으로 볼 때.
  const pic = await page.evaluate(() => {
    const v = document.querySelector('video');
    const c = Object.assign(document.createElement('canvas'), { width: 160, height: 90 });
    const g = c.getContext('2d');
    g.drawImage(v, 0, 0, 160, 90);
    const d = g.getImageData(0, 0, 160, 90).data;
    const ys = [];
    for (let i = 0; i < d.length; i += 4) ys.push((d[i] + d[i + 1] + d[i + 2]) / 3);
    const mean = ys.reduce((a, b) => a + b, 0) / ys.length;
    return { mean: Math.round(mean), sd: Math.round(Math.sqrt(ys.reduce((a, y) => a + (y - mean) ** 2, 0) / ys.length)) };
  });
  await page.locator('video').screenshot({ path: join(HOME, 'frame.png') });
  console.log(`화면 밝기 평균 ${pic.mean} · 퍼짐 ${pic.sd} · 그림 ${join(HOME, 'frame.png')}`);
  assert.ok(pic.sd > 5, `한 색 화면: ${JSON.stringify(pic)}`);
  assert.ok(video.w >= 640 && video.w <= 2560 && video.h >= 360, JSON.stringify(video)); // VIDEO_MAX_EDGE

  await page.evaluate(() => window.input.readyState === 'open' || new Promise((r) => (window.input.onopen = r)));
  // 화면이 안 바뀌는 입력도 한두 프레임 안에 반영 프레임이 나간다(1초 재전송을 기다리지 않음). 다섯 번 재서 가장 느린 값.
  let slowest = 0;
  let applied;
  for (let seq = 7; seq < 12; seq++) {
    const r = await page.evaluate(async (seq) => {
      await new Promise((ok) => setTimeout(ok, 300));
      const t0 = performance.now();
      window.input.send(JSON.stringify({ t: 'key', seq, hid_usage: 0x94, down: true }));
      for (;;) {
        const a = window.applied.find((a) => a.seq === seq);
        if (a) return { a, ms: performance.now() - t0 };
        if (performance.now() - t0 > 5000) return null;
        await new Promise((ok) => setTimeout(ok, 5));
      }
    }, seq);
    assert.ok(r, `input.applied seq ${seq} 안 옴`);
    applied = r.a;
    slowest = Math.max(slowest, Math.round(r.ms));
    console.log(`input.applied seq ${seq}: ${Math.round(r.ms)}ms`);
  }
  assert.equal(applied.t, 'input.applied');
  assert.ok(Number.isInteger(applied.rtp_ts));
  // 1초 재전송을 기다리던 잘못(최대 1000ms)이 돌아오지 않게. 보통 70~130ms, 가끔 230ms 안팎(30장/초·CPU 인코딩 — 2026-11-24).
  if (PROFILE === "release") assert.ok(slowest < 400, `input.applied 가장 느림 ${slowest}ms`);

  // FR-005 — 같은 PC 안이라 막힘이 없다: 비트레이트가 처음 값 위로 오르고, 아래로 내려가지 않는다(DL-28 — 떨어지면 화면이 흐려진다).
  // 멈춘 화면은 보낼 것이 없어 안 오른다 — 사용자 화면에 창을 띄우지 않고, 뷰어가 전체 그림을 거듭 청해 전송량을 만든다.
  await page.evaluate(() => {
    const code = `onrtctransform = ({ transformer: x }) => {
      x.readable.pipeTo(x.writable);
      setInterval(() => x.sendKeyFrameRequest().catch(() => {}), 100);
    }`;
    window.receiver.transform = new RTCRtpScriptTransform(new Worker(URL.createObjectURL(new Blob([code]))));
  });
  const rates = await waitFor('비트레이트가 오름', () => {
    const r = agentLog().split('\n').filter((l) => l.includes('"video.bitrate"')).map((l) => JSON.parse(l).fields.kbps);
    return r.some((k) => k > 4000) && r;
  });
  console.log(`비트레이트 ${rates.join(' → ')}kbps`);
  assert.ok(Math.min(...rates) >= 4000, `내려감: ${rates}`);

  console.log(`실제 화면 ${video.w}x${video.h} ${video.codec}, input.applied 가장 느림 ${slowest}ms`);
});

// FR-023 — Claude Code 훅과 같은 curl 명령으로 보낸다(hook_command). 출력 = 훅 stdout.
function curlAsk(body, headers = ['-H', 'x-webdesktop: 1']) {
  const t0 = Date.now();
  const c = spawn('curl', ['-s', '-m', '115', '-w', '\n%{http_code}', ...headers, '--data-binary', '@-', `http://127.0.0.1:${ASK_PORT}/ask`]);
  let out = '';
  c.stdout.on('data', (d) => (out += d));
  c.stdin.end(JSON.stringify(body));
  return new Promise((r) => c.on('exit', () => {
    const i = out.lastIndexOf('\n');
    r({ body: out.slice(0, i), status: Number(out.slice(i + 1)), ms: Date.now() - t0 });
  }));
}
const HOOK = { session_id: 's', cwd: String.raw`C:\work\proj`, hook_event_name: 'PermissionRequest', tool_name: 'Bash', tool_input: { command: 'echo hi' } };
const decision = (behavior, extra = {}) => ({ hookSpecificOutput: { hookEventName: 'PermissionRequest', decision: { behavior, ...extra } } });

async function viewer(viewer_id) {
  const tk = (await api('/api/ws-ticket', { method: 'POST', body: { viewer_id } })).body;
  const v = open(`${tk.hub_ws_url}?ticket=${tk.ticket}`);
  await v.opened;
  v.ws.send(JSON.stringify({ t: 'viewer.hello', viewer_id, proto: 1, now: Date.now() }));
  return v;
}

test('권한 요청: 뷰어 없으면 바로 결정 없음, 카드 허용·거부가 훅 출력으로, 늦게 붙은 뷰어도 카드를 받음', async () => {
  await waitFor('켜짐', online);
  const dev = (await api('/api/devices')).body[0];
  // 입구 지킴: 표시 머리글 없음 → 403
  assert.equal((await curlAsk(HOOK, [])).status, 403);

  const none = await curlAsk(HOOK);
  assert.equal(none.status, 200);
  assert.equal(none.body, '');
  assert.ok(none.ms < 1500, `뷰어 없을 때 ${none.ms}ms`);

  const v1 = await viewer('viewer-ask-1');
  const pending = curlAsk(HOOK);
  const m = await until(v1, (x) => x.t === 'ask.new');
  assert.deepEqual({ ...m, ask_id: 'x' }, { t: 'ask.new', ask_id: 'x', device_id: dev.id, project: 'proj', tool: 'Bash', detail: 'echo hi', truncated: false, wait_sec: 110 });
  const v2 = await viewer('viewer-ask-2');
  const again = await until(v2, (x) => x.t === 'ask.new');
  assert.equal(again.ask_id, m.ask_id);
  v1.ws.send(JSON.stringify({ t: 'ask.answer', ask_id: m.ask_id, device_id: dev.id, allow: true }));
  const r = await pending;
  assert.deepEqual(JSON.parse(r.body), decision('allow'));
  await until(v2, (x) => x.t === 'ask.done' && x.ask_id === m.ask_id);

  const file = String.raw`C:\work\proj\a.rs`;
  const p2 = curlAsk({ ...HOOK, tool_name: 'Edit', tool_input: { file_path: file } });
  const m2 = await until(v2, (x) => x.t === 'ask.new');
  assert.equal(m2.detail, file);
  v2.ws.send(JSON.stringify({ t: 'ask.answer', ask_id: m2.ask_id, device_id: dev.id, allow: false }));
  assert.deepEqual(JSON.parse((await p2).body), decision('deny', { message: '폰에서 거부했습니다' }));
  v1.ws.close();
  v2.ws.close();
});

// FR-024 — 이 PC 를 바꾸지 않는 동작(클립보드 읽기)만 실제로 돌린다. 글 내용은 찍지 않는다.
test('패널: 화면을 열지 않은 뷰어의 복사가 실제 에이전트에서 답으로 돌아옴', async () => {
  await waitFor('켜짐', online);
  const dev = (await api('/api/devices')).body[0];
  const v = await viewer('viewer-panel');
  v.ws.send(JSON.stringify({ t: 'panel.do', req_id: 'p1', device_id: dev.id, viewer_id: 'viewer-panel', action: 'copy', text: null, at: Date.now() }));
  const r = await until(v, (m) => m.t === 'panel.done');
  assert.equal(r.req_id, 'p1');
  if (r.error === null) assert.ok(r.text.length > 0 && !r.text.includes('\r\n'));
  else assert.ok(['empty', 'locked', 'too_long'].includes(r.error), r.error);
  console.log(`패널 복사: ${r.error ?? `글 ${r.text.length}자`}`);
  const logs = readdirSync(join(HOME, 'logs')).map((f) => readFileSync(join(HOME, 'logs', f), 'utf8')).join('');
  // 로그에는 동작 이름만 — 줄의 필드가 정해진 것뿐인지 본다.
  const lines = logs.split('\n').filter((l) => l.includes('"panel.')).map((l) => JSON.parse(l).fields);
  assert.ok(lines.length > 0);
  for (const f of lines) assert.deepEqual(Object.keys(f).filter((k) => !['event', 'req_id', 'action', 'error'].includes(k)), []);
  v.ws.close();
});

test('새 판이 붙어도 열린 화면은 끊기지 않고, 화면을 닫으면 옛 판이 끝난다 (DL-32)', async (t) => {
  const { page } = await openScreen(t, 'viewer-update');
  await page.evaluate(() => window.input.readyState === 'open' || new Promise((r) => (window.input.onopen = r)));
  await page.evaluate(() => {
    window.states = [];
    window.pc.oniceconnectionstatechange = () => window.states.push(window.pc.iceConnectionState);
    window.input.onclose = () => window.states.push('input closed');
  });
  const received = () => page.evaluate(async () => [...(await window.pc.getStats()).values()].find((x) => x.type === 'transport').packetsReceived);
  const old = running.at(-1);
  const twin = agent(HANDOVER);
  twin.p.stdin.end();
  await waitFor('옛 판이 넘김', () => old.out.includes('새 에이전트에 넘겼습니다'));
  await waitFor('새 판이 켜짐', online);
  // 끊긴 것을 브라우저가 알 만큼(수 초) 기다린다.
  const n = await received();
  await new Promise((r) => setTimeout(r, 8000));
  assert.deepEqual(await page.evaluate(() => window.states.filter((s) => s !== 'completed' && s !== 'connected')), [], '한 번도 끊기지 않음');
  assert.ok((await received()) > n, '옛 판이 계속 보냄');
  assert.equal(old.p.exitCode, null, '옛 판이 살아 있음');
  // 화면이 찍히는 PC 면 입력도 옛 판이 계속 받는다.
  const applied = await page.evaluate(async () => {
    window.input.send(JSON.stringify({ t: 'key', seq: 99, hid_usage: 0x94, down: true }));
    await new Promise((r) => setTimeout(r, 2000));
    return { ok: window.applied.some((a) => a.seq === 99), video: document.querySelector('video')?.videoWidth > 0 };
  });
  console.log(`넘긴 뒤 화면 ${applied.video}, 입력 반영 ${applied.ok}`);
  assert.equal(applied.ok, applied.video);
  screenWorks = applied.video;
  // 권한 요청 자리는 새 판이 가져갔다.
  await waitFor('새 판이 권한 요청 자리를 가짐', async () => (await curlAsk(HOOK, [])).status === 403);
  // 옛 판이 화면을 붙든 동안 새로 여는 화면(폰이 다시 접속)은 새 판이 찍는다. 옛 판이 끝나도 이어진다.
  const second = applied.video && (await openScreen(t, 'viewer-after-update')).page;
  if (second) {
    await waitFor('새 판이 화면을 찍음', async () => (await framesOf(second)) > 0);
    const m = await framesOf(page);
    await waitFor('앞 화면도 이어짐', async () => (await framesOf(page)) > m + 10);
  }
  await page.evaluate(() => window.pc.close());
  await waitFor('화면을 닫으면 옛 판이 끝남', () => old.p.exitCode === 0, 40_000);
  if (second) {
    const m = await framesOf(second);
    await waitFor('옛 판이 끝나도 새 화면이 이어짐', async () => (await framesOf(second)) > m + 10);
    await second.evaluate(() => window.pc.close());
    // macOS 가 새 판의 녹화를 옛 판 번호로 확인해 막는 일이 있다 — 그러면 그 화면은 끝나고, 다시 연결하면 나온다(DL-34).
    let frames = 0;
    for (let i = 0; i < 2 && !frames; i++) {
      await waitFor('켜짐', online);
      const { page: third } = await openScreen(t, `viewer-after-old-${i}`);
      for (let k = 0; k < 20 && !frames; k++) {
        await new Promise((r) => setTimeout(r, 300));
        frames = await framesOf(third);
      }
      if (!frames) console.log('첫 번에 막힘 — 다시 연결');
      await third.evaluate(() => window.pc.close());
    }
    assert.ok(frames > 0, '옛 판이 끝난 뒤 새로 연 화면');
  }
  await waitFor('켜짐 유지', online);
});

// 맥은 화면 녹화를 실행 파일 경로로 가른다 — 화면을 찍은 적 있는 쉬는 옛 판이 새 판의 확인을 가로챈 적이 있다(2026-12-31).
test('화면을 닫고 쉬는 옛 판도 새 판이 넘겨받아 화면을 찍는다 (DL-32)', async (t) => {
  const old = running.at(-1);
  const next = agent(HANDOVER);
  next.p.stdin.end();
  await waitFor('쉬던 옛 판이 끝남', () => old.p.exitCode === 0, 30_000);
  await waitFor('새 판이 켜짐', online);
  assert.equal(next.p.exitCode, null, next.out);
  const { page } = await openScreen(t, 'viewer-idle-update');
  // 앞 시험에서 영상이 안 온 PC(화면 권한 없음)는 연결까지만 본다.
  await waitFor('새 판이 화면을 찍음', async () => (await framesOf(page)) > 0 || !screenWorks);
  await page.evaluate(() => window.pc.close());
});

test('같은 기기로 두 번째 에이전트가 붙으면 앞 에이전트가 끝남', async () => {
  const [old] = running.slice(-1);
  const twin = agent();
  twin.p.stdin.end();
  const code = await Promise.race([
    new Promise((r) => old.p.once('exit', r)),
    new Promise((_, j) => setTimeout(() => j(new Error(`앞 에이전트가 끝나지 않음
${old.out}`)), 20_000)),
  ]);
  assert.equal(code, 0, old.out);
  assert.ok(old.out.includes('이 에이전트를 끝냅니다'), old.out);
  await waitFor('켜짐 유지', online);
});
