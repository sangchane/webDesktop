// 보관함 화면 시험(FR-025) — 실제 브라우저로 넣기·고치기·지우기·되돌리기·필터·연결·효과를 돌고, 허브에 저장된 값을 본다.
// 실행: node --test tools/vault.test.mjs   (hub.test·web.test 와 같은 포트를 쓴다 — 함께 돌리지 않는다)
import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { execSync, execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir, homedir } from 'node:os';
import { join, delimiter } from 'node:path';
import { chromium } from 'playwright';
import { ROOT, APP, HUB, VAULT_TOKEN, api, jwt, startStack, stopStack } from './stack.mjs';

const DEV = join(homedir(), '.claude/plugins/cache/sangchane/dev');
const found = existsSync(DEV) ? readdirSync(DEV).sort().map((v) => join(DEV, v, 'skills/ui/scripts/ui-check.mjs')).filter(existsSync).at(-1) : null;
const UI_CHECK = process.env.UI_CHECK ?? found;
const OUT = mkdtempSync(join(tmpdir(), 'webdesktop-vault-'));
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
const day = (n) => new Date(Date.now() - n * 86_400_000).toLocaleDateString('sv');
const LONG = '아주 긴 제목을 넣어도 화면이 옆으로 밀리지 않고 말줄임표로 끝나야 하는 기능 이름입니다';
const cmp = { by: 'Google', title: '자동 시험', url: 'https://example.com/', steps: [{ text: '계속 돌리기', same: true }, { text: '드문 경우', same: false, why: '아직 없음' }, { text: '기록', same: null }], gap: '차이 글', advice: '좁히는 글' };
const ITEMS = [
  { id: 'draw', title: '구조를 그림으로', short: '구조 그림', name: 'draw · 드로우', cat: 3, st: 2, found: day(100), ap: { day: day(90), places: ['모든 프로젝트'] }, usage: { n: 0 }, cmp, near: [['graph', '둘 다 그림']], sum: '한 장으로 그립니다.', when: '구조가 안 보일 때', url: 'https://www.instagram.com/p/x/' },
  { id: 'graph', title: '관계 지도', name: 'graph', cat: 3, st: 2, found: day(100), ap: { day: day(80), places: ['모든 프로젝트'] }, usage: { n: 40 }, fx: { what: '찾는 시간', before: 10, after: 4, unit: '분' }, ev: [[day(1), 'WebDesktop']] },
  { id: 'parts', title: '화면 부품 모음', name: 'parts', cat: 1, st: 0, found: day(40), ap: { day: day(39), places: ['dev:ui 스킬'] }, gone: '다른 변경에 덮였습니다', ev: [[day(1), 'WebDesktop'], [day(5), 'dev']] },
  { id: 'long', title: LONG, name: 'x'.repeat(60), cat: 1, st: 1, found: day(3), sum: '가'.repeat(400) },
  { id: 'old', title: '문서를 글로', name: 'old', cat: 4, st: 1, found: day(111), memo: '나중에 볼 것' },
];

let browser, desk, phone;
const vault = async () => (await api('/api/vault')).body;
const item = async (id) => (await vault()).items.find((i) => i.id === id);
async function until(fn, what) {
  for (let k = 0; k < 80; k++) {
    if (await fn()) return;
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`기다림 초과: ${what}`);
}
async function page(opts, path = '/#vault') {
  const ctx = await browser.newContext({ extraHTTPHeaders: { 'cf-access-jwt-assertion': jwt() }, ...opts });
  const p = await ctx.newPage();
  p.on('pageerror', (e) => assert.fail(`웹앱 오류: ${e.message}`));
  await p.goto(APP + path);
  return p;
}
async function snap(p, name) {
  const html = (await p.content()).replace(/<script[\s\S]*?<\/script>/g, '').replace(/<link[^>]+(modulepreload|preload)[^>]*>/g, '').replace(/src="\/api[^"]*"/g, `src="data:image/png;base64,${PNG.toString('base64')}"`);
  writeFileSync(join(OUT, `${name}.html`), html);
  await p.screenshot({ path: join(OUT, `${name}.png`) });
}

before(async () => {
  execSync('trunk build --release', { cwd: join(ROOT, 'crates/web'), stdio: 'ignore', env: { ...process.env, PATH: `${join(homedir(), '.cargo', 'bin')}${delimiter}${process.env.PATH}` } });
  await startStack();
  browser = await chromium.launch();
});
after(async () => {
  await browser?.close();
  stopStack();
});

test('빈 보관함: 넣는 법을 알려 주고, 첫 화면과 오간다', async () => {
  phone = await page({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true }, '/');
  await phone.getByRole('button', { name: '보관함' }).tap();
  await phone.getByText('아직 아무것도 없습니다').waitFor();
  await snap(phone, 'empty');
  await phone.getByRole('button', { name: '컴퓨터', exact: true }).tap();
  await phone.getByText('아직 기기가 없습니다').waitFor();
  assert.equal(new URL(phone.url()).hash, '');
  await phone.getByRole('button', { name: '보관함' }).tap();
});

test('넣기: 링크와 캡처가 받은 것에 남고, 고치고 지우고 되돌린다', async () => {
  await phone.getByRole('button', { name: '넣기' }).tap();
  const box = phone.getByRole('dialog');
  await box.getByRole('button', { name: '넣기' }).tap();
  await box.getByText('하나를 넣으세요').waitFor();
  await box.getByRole('textbox').fill('https://www.instagram.com/reel/abc/');
  await box.locator('input[type=file]').setInputFiles([{ name: 'a.png', mimeType: 'image/png', buffer: PNG }, { name: 'b.png', mimeType: 'image/png', buffer: PNG }]);
  await box.getByText('캡처 2장 고름').waitFor();
  await box.getByRole('button', { name: '넣기' }).tap();
  await phone.getByText('받은 것 1개').tap();
  const [i] = (await vault()).inbox;
  assert.deepEqual([i.text, i.pics], ['https://www.instagram.com/reel/abc/', 2]);
  const pic = await fetch(`${HUB}/agent/vault/pic/inbox/${i.id}/1`, { headers: { authorization: `Bearer ${VAULT_TOKEN}` } });
  assert.ok(Buffer.from(await pic.arrayBuffer()).equals(PNG));
  await phone.locator('#inbox').getByRole('button', { name: '고치기' }).tap();
  await phone.getByRole('dialog').getByRole('textbox').fill('고친 글');
  await phone.getByRole('button', { name: '변경 저장' }).tap();
  await until(async () => (await vault()).inbox[0].text === '고친 글', '받은 것 고치기');
  await phone.locator('#inbox').getByRole('button', { name: '지우기' }).tap();
  await until(async () => (await vault()).inbox[0].deleted, '받은 것 지우기');
  await phone.locator('.toast').getByRole('button', { name: '되돌리기' }).tap();
  await until(async () => !(await vault()).inbox[0].deleted, '받은 것 되돌리기');
});

test('정리 도구: 받은 것을 꺼내고, 실패한 까닭과 정리한 수가 화면에 보인다', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'webdesktop-research-'));
  writeFileSync(join(dir, 'history.jsonl'), '');
  const track = async (...a) => (await promisify(execFile)('uv', ['run', '-q', '--no-project', 'python', '-B', join(ROOT, 'tools/research/track.py'), ...a], { env: { ...process.env, VAULT_URL: HUB, VAULT_TOKEN, RESEARCH_DIR: dir, CLAUDE_CONFIG_DIR: dir } })).stdout;
  const [{ id }] = (await vault()).inbox;
  assert.match(await track('inbox'), new RegExp(`\\[${id}\\][\\s\\S]*받은 것 1개`));
  assert.ok(readFileSync(join(dir, '받은것', id, '1.png')).equals(PNG));
  await track('fail', id, '비공개 게시물이라 읽지 못했습니다');
  await track('sync');
  assert.equal((await vault()).run.end, 0, '맞추기만으로 정리가 끝나지 않는다');
  await track('end');
  assert.ok((await vault()).run.end > 0);
  await phone.reload();
  await phone.locator('#run').getByText('0개 정리함, 1개 실패').waitFor();
  await phone.getByText('받은 것 1개').tap();
  await phone.getByText('비공개 게시물이라').waitFor();
  await snap(phone, 'run-phone');
  // 글을 고치면 옛 까닭은 지운다.
  await phone.locator('#inbox').getByRole('button', { name: '고치기' }).tap();
  await phone.getByRole('dialog').getByRole('textbox').fill('https://www.instagram.com/p/new/');
  await phone.getByRole('button', { name: '변경 저장' }).tap();
  await until(async () => (await vault()).inbox[0].err === '', '까닭 지우기');
  await assert.rejects(track('done', id), '본 뒤에 바뀐 글은 빼지 않는다');
  await track('inbox');
  await track('done', id);
  await assert.rejects(track('done', id), '두 번 세지 않는다');
  await track('end');
  assert.equal((await vault()).run.done, 1);
  await phone.reload();
  await phone.locator('#run').getByText('1개 정리함').waitFor();
  rmSync(dir, { recursive: true, force: true });
});

test('목록: 카테고리 개수, 찾기, 필터, 상태 바꾸기와 되돌리기', async () => {
  for (const { id, ...i } of ITEMS) assert.equal((await api(`/api/vault/item/${id}`, { method: 'PATCH', body: i })).status, 200, id);
  assert.equal((await api('/api/vault/meta/all', { method: 'PATCH', body: { ...cmp, by: 'Thoughtworks' } })).status, 200);
  await fetch(`${HUB}/agent/vault/pic/item/graph/0`, { method: 'PUT', body: PNG, headers: { authorization: `Bearer ${VAULT_TOKEN}` } });
  desk = await page({ viewport: { width: 1440, height: 900 } });
  const rows = desk.locator('.row');
  await until(async () => (await rows.count()) === 5, '다섯 줄');
  assert.match(await desk.locator('[data-cat="3"]').innerText(), /그림·설명\s*2/);
  await snap(desk, 'list');
  await desk.getByRole('searchbox').fill('드로우');
  await until(async () => (await rows.count()) === 1, '다른 이름으로 찾기');
  await desk.getByRole('searchbox').fill('');
  await desk.getByRole('button', { name: '필터' }).click();
  await desk.getByRole('dialog').getByRole('button', { name: '사라짐' }).click();
  await desk.getByRole('button', { name: '1개 보기' }).click();
  assert.equal(await rows.count(), 1);
  await desk.getByRole('button', { name: '모두 지우기' }).click();
  await desk.locator('.row[data-item=old]').click();
  await desk.locator('.four').getByRole('button', { name: '쓰는 중' }).click();
  await until(async () => (await item('old')).st === 2, '상태');
  await desk.locator('.toast').getByRole('button', { name: '되돌리기' }).click();
  await until(async () => (await item('old')).st === 1, '상태 되돌리기');
});

test('자세히: 메모·효과·체감을 적고, 적던 글이 다른 단추 때문에 지워지지 않는다', async () => {
  const det = desk.locator('.det');
  await det.getByLabel('무엇을 쟀나').fill('옮긴 시간');
  await det.getByLabel('체감 점수').getByRole('button', { name: '4' }).click();
  await until(async () => (await item('old')).feel === 4, '체감');
  assert.equal(await det.getByLabel('무엇을 쟀나').inputValue(), '옮긴 시간');
  await det.getByLabel('전', { exact: true }).fill('10');
  await det.getByLabel('후', { exact: true }).fill('4.5');
  await det.getByLabel('단위').fill('분');
  await det.getByRole('button', { name: '효과 적기' }).click();
  await until(async () => (await item('old')).fx?.after === 4.5, '효과');
  await det.getByLabel('메모').fill('둘째 메모');
  await det.getByLabel('메모').blur();
  await until(async () => (await item('old')).memo === '둘째 메모', '메모');
  await desk.locator('.row[data-item=draw]').click();
  await det.getByText('3단계 중 1단계가 같습니다').waitFor();
  assert.equal(await det.getByRole('link', { name: '인스타 원본 열기' }).getAttribute('href'), ITEMS[0].url);
});

test('고치기: 제목과 적용한 곳을 바꾸고, 틀린 값은 이유를 말한다', async () => {
  await desk.locator('.row[data-item=old]').click();
  await desk.locator('.det').getByRole('button', { name: '고치기' }).click();
  const box = desk.getByRole('dialog');
  await box.getByLabel('쉬운 제목').fill('문서를 글로 바꾸기');
  await box.getByLabel('적용한 곳').fill('dev, WebDesktop');
  await box.getByRole('button', { name: '변경 저장' }).click();
  await box.getByText('적용한 곳과 적용한 날을 함께').waitFor();
  await snap(desk, 'edit');
  await box.getByLabel('적용한 날').fill(day(2));
  await box.getByLabel('원본 주소').fill('javascript:alert(1)');
  await box.getByRole('button', { name: '변경 저장' }).click();
  await box.getByText('https:// 로 시작').waitFor();
  await box.getByLabel('원본 주소').fill('');
  await box.getByRole('button', { name: '변경 저장' }).click();
  await until(async () => (await item('old')).title === '문서를 글로 바꾸기', '제목');
  assert.deepEqual((await item('old')).ap, { day: day(2), places: ['dev', 'WebDesktop'] });
  assert.equal((await item('old')).memo, '둘째 메모', '다른 칸은 그대로');
});

test('두 곳에서 고침: 창을 연 뒤 PC 가 고친 칸과 메모가 남는다', async () => {
  const det = desk.locator('.det');
  await det.getByRole('button', { name: '고치기' }).click();
  const pc = (body) => fetch(`${HUB}/agent/vault/item/old`, { method: 'PATCH', body: JSON.stringify(body), headers: { authorization: `Bearer ${VAULT_TOKEN}` } });
  assert.equal((await pc({ sum: 'PC가 쓴 요약', memo: 'PC 메모' })).status, 200);
  await desk.getByRole('dialog').getByLabel('게시물 요점').fill('폰이 쓴 요점');
  await desk.getByRole('button', { name: '변경 저장' }).click();
  await until(async () => (await item('old')).core === '폰이 쓴 요점', '요점');
  assert.equal((await item('old')).sum, 'PC가 쓴 요약');
  // 허브에 저장된 뒤에도 창은 답이 와야 닫힌다 — 떠 있는 동안 뒤의 칸은 입력을 받지 않는다.
  await desk.getByRole('dialog').waitFor({ state: 'hidden' });
  await det.getByLabel('메모').fill('폰 메모');
  await det.getByLabel('메모').blur();
  await until(async () => (await item('old')).memo === 'PC 메모\n폰 메모', '메모 둘 다');
  await until(async () => (await det.getByLabel('메모').inputValue()) === 'PC 메모\n폰 메모', '칸도 새 값');
});

test('지우기: 목록에서 빠지고, 지운 것에서 되돌린다', async () => {
  await desk.locator('.det').getByRole('button', { name: '지우기' }).click();
  await until(async () => (await item('old')).deleted, '지우기');
  assert.equal(await desk.locator('.row').count(), 4);
  await desk.reload();
  await desk.getByText('지운 것 2개').click(); // 정리 도구가 뺀 링크와 함께
  await desk.locator('#trash li').filter({ hasText: '문서를 글로' }).getByRole('button', { name: '되돌리기' }).click();
  await until(async () => !(await item('old')).deleted, '되돌리기');
  await until(async () => (await desk.locator('.row').count()) === 5, '다시 다섯 줄');
});

test('저장이 실패하면 이유를 말하고 허브의 값으로 돌아간다', async () => {
  // 다른 기능을 보는 중에 눌러도 바꾼 그 기능이 되돌아간다.
  await desk.locator('.row[data-item=draw]').click();
  await desk.getByRole('button', { name: '연결', exact: true }).click();
  await desk.locator('.four').getByRole('button', { name: '볼 것' }).click();
  await desk.locator('[data-node=graph]').click();
  await desk.locator('.toast').getByRole('button', { name: '되돌리기' }).click();
  await until(async () => (await item('draw')).st === 2 && (await item('graph')).st === 2, '그 기능만 되돌아감');
  await desk.getByRole('button', { name: '목록', exact: true }).click();
  await desk.locator('.row[data-item=draw]').click();
  await desk.route('**/api/vault/item/**', (r) => (r.request().method() === 'PATCH' ? r.abort() : r.continue()));
  await desk.locator('.four').getByRole('button', { name: '안 씀' }).click();
  await desk.getByText('저장하지 못했습니다').waitFor();
  await until(async () => (await desk.locator('.four').getByRole('button', { name: '쓰는 중' }).getAttribute('aria-pressed')) === 'true', '되돌아감');
  await desk.locator('.det').getByRole('button', { name: '고치기' }).click();
  await desk.getByRole('dialog').getByLabel('요약').fill('끊겨도 남아야 하는 글');
  await desk.getByRole('button', { name: '변경 저장' }).click();
  await desk.getByRole('dialog').getByText('저장하지 못했습니다').waitFor();
  assert.equal(await desk.getByRole('dialog').getByLabel('요약').inputValue(), '끊겨도 남아야 하는 글');
  await desk.unroute('**/api/vault/item/**');
  await desk.getByRole('button', { name: '닫기' }).click();
});

test('연결·날짜별·효과: 폰과 넓은 화면', async () => {
  await phone.reload();
  await phone.getByRole('button', { name: '연결' }).tap();
  await phone.locator('[data-node="모든 프로젝트"]').waitFor();
  await snap(phone, 'map-phone');
  assert.equal(await phone.locator('[data-node=WebDesktop]').count(), 1);
  await phone.locator('[data-node=draw]').tap();
  assert.ok((await phone.locator('.g .fade').count()) > 0, '이어진 것만 밝다');
  await phone.locator('.toast').getByRole('button', { name: '자세히' }).tap();
  await phone.locator('.det.shown').getByText('한 장으로 그립니다.').waitFor();
  await snap(phone, 'detail-phone');
  await phone.getByRole('button', { name: '목록으로' }).tap();
  await phone.getByRole('button', { name: '날짜별' }).tap();
  await phone.getByText('어제').first().waitFor();
  await snap(phone, 'day-phone');
  await phone.getByRole('button', { name: '효과' }).tap();
  await phone.getByText('찾은 5개 중 3개를 쓰고 있습니다').waitFor();
  await snap(phone, 'fx-phone');
  await phone.reload();
  await phone.getByText('찾은 5개 중').waitFor();
  for (const [name, f] of [['연결', 'map'], ['효과', 'fx']]) {
    await desk.getByRole('button', { name, exact: true }).click();
    await desk.waitForTimeout(200);
    await snap(desk, f);
  }
  for (const p of [phone, desk]) assert.ok(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth), '가로 스크롤 없음');
});

test('ui-check: 보관함 화면', { skip: !UI_CHECK && 'ui-check 없음' }, async () => {
  const run = promisify(execFile);
  const pages = [['empty', '390'], ['run-phone', '390,320'], ['list', '1440,390,320'], ['map-phone', '390'], ['map', '1440'], ['day-phone', '390'], ['detail-phone', '390,320'], ['fx-phone', '390,320'], ['fx', '1440'], ['edit', '1440']];
  const bad = [];
  // 셋씩 — 브라우저 아홉 개를 한꺼번에 띄우지 않는다.
  for (let k = 0; k < pages.length; k += 3) {
    await Promise.all(pages.slice(k, k + 3).map(([n, w]) => run('node', [UI_CHECK, join(OUT, `${n}.html`), '--widths', w, '--out', join(OUT, n)]).catch((e) => bad.push(`${n}: ${e.stdout}`))));
  }
  console.log(`그림: ${OUT}`);
  assert.deepEqual(bad, []);
});
