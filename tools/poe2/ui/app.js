'use strict';

const $ = id => document.getElementById(id);
const host = window.chrome?.webview;
const send = (cmd, options={}) => host?.postMessage({cmd,...options});
const sample = [
  '物品类别: 弓','稀有度: 稀有','暮色 破风','双弦弓','--------',
  '物理伤害: 124-236 (augmented)','元素伤害: 18-42, 8-72','混沌伤害: 12-28',
  '暴击几率: 6.5%','每秒攻击次数: 1.60 (augmented)','--------','物品等级: 82','--------',
  '物理伤害提高 128%','攻击速度提高 16%','附加 18 - 42 火焰伤害'
].join('\n');
const element = (tag, text, cls='') => {
  const el = document.createElement(tag);
  if (text != null) el.textContent = text;
  el.className = cls;
  return el;
};
const option = (parent, text, value) => $(parent).add(new Option(text, value));
const val = id => $(id).value.trim();
const now = () => new Date().toLocaleString('zh-CN',{hour12:false});
const saved = (name, fallback) => {
  try { return JSON.parse(localStorage.getItem(name)) ?? fallback; } catch { return fallback; }
};
const save = (name,data) => { try { localStorage.setItem(name,JSON.stringify(data)); } catch { error('浏览器未允许本地存储，数据仅保留到关闭窗口。'); } };
function error(text='') {
  $('error').hidden = !text;
  $('error').textContent = text;
  if (text) window.scrollTo(0,0);
}
function link(text,url) {
  const a = element('a',text);
  a.href = url;
  a.target = '_blank';
  a.rel = 'noopener noreferrer';
  return a;
}
document.addEventListener('click', e => {
  const a = e.target.closest('a');
  if (!a) return;
  if (host) {
    e.preventDefault();
    send('open',{url:a.href});
  }
});
document.querySelectorAll('a').forEach(a => { a.target = '_blank'; a.rel = 'noopener noreferrer'; });

let current, baseline, view, isSample, previousText = null;
function show(id) {
  view = id;
  error();
  for (const button of document.querySelectorAll('nav button')) {
    const active = button.dataset.view === id;
    button.toggleAttribute('aria-current',active);
    if (active) button.setAttribute('aria-current','page');
    $(button.dataset.view).hidden = !active;
  }
  $('importBar').hidden = id === 'bd';
  $('scanning').hidden = true;
  editor(false);
  if (id === 'trade') requestData(['leagues','items','stats']);
  if (id === 'bd') {
    drawGuides();
    requestData(['guides']);
    $('keyword').focus();
  }
  window.scrollTo(0,0);
}
for (const button of document.querySelectorAll('nav button')) button.onclick = () => show(button.dataset.view);
$('toTrade').onclick = () => show('trade');
$('pin').onclick = () => send('pin');
$('capture').onclick = () => send('capture');
$('cancel').onclick = () => show('gear');

function editor(open) {
  if (!open && previousText !== null) {
    $('raw').value = previousText;
    previousText = null;
    $('preview').removeAttribute('src');
    $('review').hidden = $('original').hidden = $('cancel').hidden = true;
  }
  $('editor').hidden = !open;
  $('edit').setAttribute('aria-expanded',String(open));
  $('edit').textContent = open ? '收起文本' : '编辑文本';
  if (open) {
    $('raw').focus({preventScroll:true});
    if (previousText === null) $('raw').select();
    else $('raw').setSelectionRange(0,0);
  }
}

function reviewImage({image,text,note}) {
  if ($('scanning').hidden) return;
  $('scanning').hidden = true;
  previousText = $('raw').value;
  $('review').hidden = $('original').hidden = $('cancel').hidden = false;
  $('preview').src = 'data:image/png;base64,' + image;
  $('raw').value = normalizeOcr(text);
  $('reviewNote').textContent = note || (text ? '请对照原图核对底材、伤害区间和攻速。可直接修改识别文字，确认后再分析。' : '未识别到文字，请对照原图输入属性，或取消后重新框选。');
  editor(true);
  if (text) {
    try { parseItem($('raw').value,true); }
    catch (err) { error(err.message); }
  }
}

function useItem(text, example=false, keepView=false, screenshot=false) {
  try {
    const parsed = parseItem(text,screenshot);
    current = parsed;
    isSample = example;
    drawGear();
    fillTrade();
    show(keepView && view === 'trade' ? 'trade' : 'gear');
    $('raw').value = text;
  } catch (err) { error(err.message); }
}
$('sample').onclick = () => useItem(sample,true,true);
$('edit').onclick = () => editor($('editor').hidden);
$('editor').onsubmit = e => { e.preventDefault(); useItem($('raw').value, $('raw').value === sample, true, previousText !== null); };
$('raw').oninput = () => error();
$('clear').onclick = () => { error(); $('raw').value = ''; $('raw').focus(); };
$('paste').onclick = async () => {
  if (host) return send('paste');
  try { useItem(await navigator.clipboard.readText(), false, true); }
  catch { editor(true); error('无法读取剪贴板，请在文本框内按 Ctrl+V。'); }
};
document.addEventListener('paste', e => {
  if (host && view !== 'bd' && !e.target.matches('input') && e.clipboardData.files[0]?.type.startsWith('image/')) {
    e.preventDefault();
    return send('paste');
  }
  if (e.target.matches('input,textarea') || view === 'bd') return;
  e.preventDefault();
  useItem(e.clipboardData.getData('text/plain'),false,true);
});
document.addEventListener('keydown', e => {
  if (e.key === 'Escape') {
    if (previousText !== null || !$('scanning').hidden) show('gear');
    else if (!$('editor').hidden) editor(false);
    else if (host) send('hide');
  }
  if (e.key === 'Enter' && e.ctrlKey && !$('editor').hidden) $('editor').requestSubmit();
});
$('compare').onclick = () => { baseline = current; drawGear(); };
$('forget').onclick = () => { baseline = null; drawGear(); };

const damageNames = {physical:'物理',elemental:'元素',chaos:'混沌'};
const propNames = {...panelNames,ilvl:'物品等级'};
function row(table, cells, heading=false, cls='') {
  const tr = element('tr',null,cls);
  for (const cell of cells) tr.append(element(heading?'th':'td',cell));
  table.append(tr);
}
function drawGear() {
  const {name,type,rarity,stats,damage,total,mods,corrupted} = current;
  $('name').textContent = name || type || '自定义面板';
  $('name').className = rarity;
  $('identity').textContent = [rarityNames[rarity], name && type, corrupted && '已腐化'].filter(Boolean).join(' · ');
  $('example').hidden = !isSample;
  $('baseline').hidden = !baseline;
  $('compare').disabled = total == null || current === baseline;
  $('compare').textContent = baseline ? (current === baseline ? '已设为对比' : '替换对比') : '设为对比';
  if (baseline) $('baseline').firstElementChild.textContent = '对比装备　' + (baseline.name || baseline.type || '自定义') + ' · ' + formatNumber(baseline.total) + ' DPS';
  const panel = $('damage');
  panel.replaceChildren();
  const title = element('div',null,'line');
  title.append(element('h2', damage.length ? '武器 DPS' : '装备属性', 'grow'));
  const delta = element('span');
  delta.id = 'delta';
  if (total != null && baseline && baseline !== current) {
    const change = total - baseline.total;
    const sign = change > 0 ? '+' : '';
    delta.textContent = sign + formatNumber(change) + (baseline.total ? ' (' + sign + formatNumber(change*100/baseline.total) + '%)' : '');
    delta.className = change > 0 ? 'up' : change < 0 ? 'down' : '';
  }
  const number = element('span',total == null ? '—' : formatNumber(total));
  number.id = 'total';
  title.append(delta,number);
  panel.append(title);
  if (damage.length) {
    const track = element('div',null,'track');
    track.setAttribute('aria-hidden','true');
    const table = element('table');
    row(table,['伤害','面板区间','平均单击','DPS'],true);
    for (const d of damage) {
      if (d.mean) {
        const bar = element('i',null,d.key);
        bar.style.flex = d.mean;
        track.append(bar);
      }
      row(table,[damageNames[d.key], formatNumber(d.low) + ' – ' + formatNumber(d.high), formatNumber(d.mean), d.dps == null ? '—' : formatNumber(d.dps)],false,d.key);
    }
    panel.append(track,table);
  }
  $('explain').textContent = total != null ? '各类平均单击伤害之和 × 每秒攻击次数。面板已含本地词缀和品质，不计暴击、技能、换弹与角色加成。' :
    damage.length ? '缺少有效的每秒攻击次数，无法计算 DPS。请检查装备文本。' : '这件物品没有攻击伤害面板，可直接按底材、稀有度和词缀查价。';
  $('properties').replaceChildren();
  for (const [key,label] of Object.entries(propNames)) {
    if (stats[key] != null) $('properties').append(element('dt',label),element('dd',formatNumber(stats[key]) + (units[key] || '')));
  }
  if (!$('properties').children.length) $('properties').append(element('dt','未识别到面板属性'));
  $('mods').replaceChildren(...mods.map(mod => element('li',mod)));
  $('modTitle').hidden = !mods.length;
}

// 只缓存公开的资料和用户的偏好。装备原文、挂单与登录信息均不写入本地索引。
const loading = new Set(), fetched = new Set();
let bases = [], uniques = [], statMap = new Map(), guideCache = saved('guideIndex',{rows:[]});
let ticket = 0, busy = false, leagueChanged = false;
const favourites = new Map(saved('favourites',[]));
function requestData(keys,force=false) {
  if (!host) return;
  for (const cmd of keys) {
    if (loading.has(cmd) || (!force && fetched.has(cmd))) continue;
    loading.add(cmd);
    send(cmd);
  }
  $('reload').disabled = ['items','stats','leagues'].some(k => loading.has(k));
  $('refresh').disabled = loading.has('guides');
  if (loading.has('guides')) drawGuides();
  if ($('reload').disabled) $('source').textContent = '正在更新国服数据…';
}

function applyData(cmd, data) {
  if (cmd === 'guides') {
    guideCache = {rows:readGuides(data),time:now()};
    save('guideIndex',guideCache);
    return;
  }
  const groups = JSON.parse(data).result;
  if (!groups?.length) throw Error('未获取到国服资料。');
  if (cmd === 'leagues') {
    const ids = groups.filter(g => g.realm === 'poe2').map(g => g.id);
    if (!ids.length) throw Error('未获取到国服赛季。');
    save('seasons',ids);
    setSeasons(ids);
  } else if (cmd === 'items') {
    const items = groups.flatMap(g => g.entries);
    bases = [...new Set(items.map(e => e.type).filter(Boolean))].sort((a,b) => b.length - a.length);
    uniques = items.filter(e => e.name && !e.disc);
    $('catalog').replaceChildren(...bases.map(text => new Option(text,text)));
    $('uniques').replaceChildren(...uniques.map(u => new Option(u.type,u.name)));
    if (current.rarity === 'magic' && val('base') === current.type) {
      $('base').value = tradeIdentity(current,bases).type;
      resetPrices();
    }
    checkBase();
  } else if (cmd === 'stats') {
    statMap = statIndex(groups);
    if ($('statList').querySelector(':checked')) resetPrices();
    drawStats();
  }
}

function setSeasons(ids) {
  $('seasons').replaceChildren(...ids.map(id => new Option(id,id)));
  if (!leagueChanged) {
    const last = saved('league','');
    const league = ids.includes(last) ? last : ids[0];
    if (val('league') !== league) { $('league').value = league; resetPrices(); }
  }
}
function checkBase() {
  $('baseWarning').hidden = !bases.length || !val('base') || bases.includes(val('base'));
}
function drawLimits(container, rows) {
  $(container).replaceChildren();
  for (const {id,text,min} of rows) {
    const upper = id === 'reload_time';
    const label = element('label');
    const check = element('input');
    check.type = 'checkbox';
    check.value = id;
    const value = element('input');
    value.type = 'number';
    value.min = '.01';
    value.step = 'any';
    value.disabled = true;
    value.value = min;
    value.setAttribute('aria-label',text + (upper ? ' 上限' : ' 下限'));
    check.onchange = () => { value.disabled = !check.checked; };
    label.append(check,element('span',text + (upper ? ' ≤' : ' ≥')),value);
    if (units[id]) label.append(units[id]);
    $(container).append(label);
  }
}
function drawStats() {
  drawLimits('statList',matchStats(current.mods,statMap,current.damage.length > 0));
}

function resetPrices() {
  ticket++;
  $('results').replaceChildren();
  $('manualResults').replaceChildren();
}
function suggestMin() {
  const part = {edps:'elemental',pdps:'physical'}[val('metric')];
  const dps = part ? current.damage.find(d => d.key === part)?.dps : current.total;
  $('min').value = current.rarity !== 'unique' && dps >= 2 ? Math.floor(dps * .9) : '';
}
function fillTrade() {
  const identity = tradeIdentity(current,bases);
  $('base').value = identity.type;
  $('unique').value = identity.name;
  $('rarity').value = identity.rarity;
  $('corrupted').value = current.corrupted ? 'true' : '';
  $('uniqueField').hidden = identity.rarity !== 'unique';
  $('metric').value = 'dps';
  checkBase();
  suggestMin();
  drawLimits('panelList',Object.entries(panelNames).filter(([id]) => current.stats[id] > 0).map(([id,text]) => ({id,text,min:current.stats[id]})));
  drawStats();
  $('prices').value = '';
  resetPrices();
  $('tradeHint').textContent = (isSample ? '当前为示例装备。' : '') + (!current.rarity ? '未识别稀有度，默认不限。' : '') + (val('min') ? '默认下限取武器 DPS 的 90%，可改或清空。' : '') + '仅查立即购买挂单。勾选属性或词缀后可调整数值。';
}
function conditions() {
  const league = val('league');
  const limits = (id,key) => [...$(id).querySelectorAll(':checked')].map(input => ({id:input.value,[key]:input.parentElement.querySelector('input[type=number]').value}));
  const body = tradeQuery({type:val('base'), name:val('rarity') === 'unique' ? val('unique') : '', rarity:val('rarity'), metric:val('metric'), min:val('min'), currency:val('currency'),
    corrupted:val('corrupted'),panel:limits('panelList','value'),stats:limits('statList','min')});
  const url = tradeUrl(league,body);
  save('league',league);
  return {league,body,url};
}
function showPrices(box, prices) {
  const groups = summarize(prices);
  if (!groups.length) { box.append(element('p','没有可统计的标价。')); return; }
  const table = element('table');
  row(table,['通货','样本','最低','中位数','最高'],true);
  for (const {currency,values,median} of groups) row(table,[currencies[currency] || currency,values.length,formatNumber(values[0]),formatNumber(median),formatNumber(values.at(-1))]);
  box.append(table,element('p','统计所列样本，未换算通货。挂单价不代表成交价。'));
}
function showQuote(result) {
  const box = $('results');
  box.replaceChildren();
  if (result.cooldown) box.textContent = '市集限流，请在 ' + result.cooldown + ' 秒后重试。';
  else if (result.error) box.textContent = result.error + ' 可用网页市集查看，或粘贴报价。';
  else if (!result.total) box.textContent = '没有匹配的挂单。请尝试降低 DPS 或取消部分词缀。';
  else {
    box.append(element('p',val('league') + ' · ' + now() + ' · 匹配 ' + result.total + ' 条，按最低价取前 10 条'));
    showPrices(box,result.prices);
    box.append(link('查看本次市集结果',tradeUrl(val('league'),null,result.id)));
  }
  if (view === 'trade') box.scrollIntoView({block:'nearest'});
}
for (const [key,text] of Object.entries(rarityNames)) option('rarity',text,key);
for (const [key,text] of Object.entries(currencies)) option('currency',text,key);
$('league').oninput = () => { leagueChanged = true; $('prices').value = ''; };
$('base').oninput = checkBase;
$('filters').oninput = resetPrices;
$('rarity').onchange = () => { $('uniqueField').hidden = val('rarity') !== 'unique'; };
$('unique').onchange = () => {
  const item = uniques.find(u => u.name === val('unique'));
  if (item && !uniques.some(u => u.name === item.name && u.type === val('base'))) $('base').value = item.type;
  checkBase();
};
$('metric').onchange = suggestMin;
$('restore').onclick = fillTrade;
$('reload').onclick = () => requestData(['leagues','items','stats'],true);
$('external').onclick = () => {
  try {
    const {url} = conditions();
    if (host) send('open',{url}); else window.open(url,'_blank','noopener,noreferrer');
  } catch (err) { error(err.message); }
};
$('filters').onsubmit = e => {
  e.preventDefault();
  if (busy) return;
  try {
    error();
    const {league,body} = conditions();
    busy = true;
    $('search').disabled = true;
    $('results').textContent = '请在腾讯官方窗口完成登录，登录后会继续本次查询。';
    send('search',{league,body,ticket:++ticket});
  } catch (err) { error(err.message); }
};
$('prices').oninput = () => $('manualResults').replaceChildren();
$('aggregate').onclick = () => {
  const box = $('manualResults');
  box.replaceChildren(element('p','手动报价 · ' + val('league')));
  showPrices(box,parsePrices(val('prices')));
  box.scrollIntoView({block:'nearest'});
};

function drawGuides() {
  const keyword = val('keyword'), job = val('job');
  const fav = $('favOnly').getAttribute('aria-pressed') === 'true';
  const rows = searchGuides(fav ? [...favourites.values()] : [...guideCache.rows,...picks],job,keyword);
  $('count').textContent = rows.length + ' 篇 · ' + (fav ? '本地收藏' : loading.has('guides') ? '更新中…' : guideCache.time ? '踩蘑菇 · ' + guideCache.time : '内置索引');
  $('guideList').replaceChildren();
  if (!rows.length) $('guideList').append(element('p',fav ? '没有符合条件的收藏。' : '未找到匹配攻略，请减少关键词或改为全部职业。'));
  for (const guide of rows) {
    const row = element('div',null,'guide');
    const saveBtn = element('button',favourites.has(guide.id) ? '已收藏' : '收藏','flat');
    saveBtn.setAttribute('aria-pressed',String(favourites.has(guide.id)));
    saveBtn.onclick = () => {
      if (favourites.has(guide.id)) favourites.delete(guide.id); else favourites.set(guide.id,guide);
      save('favourites',[...favourites]);
      drawGuides();
    };
    row.append(element('span',guide.job),link(guide.title,'https://www.caimogu.cc/post/' + guide.id + '.html'),saveBtn);
    $('guideList').append(row);
  }
  $('video').href = 'https://search.bilibili.com/all?keyword=' + encodeURIComponent('流放之路2 国服 BD ' + job + ' ' + keyword);
}
for (const job of new Set(picks.map(row => row.job))) option('job',job,job);
$('keyword').oninput = $('job').onchange = drawGuides;
$('favOnly').onclick = () => {
  $('favOnly').setAttribute('aria-pressed',String($('favOnly').getAttribute('aria-pressed') !== 'true'));
  drawGuides();
};
$('refresh').onclick = () => requestData(['guides'],true);

if (host) {
  host.addEventListener('message', ({data:m}) => {
    if (m.cmd === 'error') {
      if (!$('scanning').hidden) show('gear');
      return error(m.error);
    }
    if (m.cmd === 'scanning') {
      show('gear');
      $('importBar').hidden = $('gear').hidden = true;
      $('scanning').hidden = false;
      return;
    }
    if (m.cmd === 'review') return reviewImage(m);
    if (m.cmd === 'item') return useItem(m.text,false,!m.hotkey);
    if (m.cmd === 'ready' || m.cmd === 'pin') {
      $('pin').hidden = false;
      $('pin').setAttribute('aria-pressed',String(m.pinned));
      if (m.cmd === 'ready') {
        $('capture').hidden = false;
        $('hint').textContent = m.captureKey ? '悬停装备，按 Ctrl+Alt+X 框选' : 'Ctrl+Alt+X 被占用，请用延时框选';
        $('keys').textContent = (m.captureKey ? 'Ctrl+Alt+X 框选' : 'Ctrl+Alt+X 被占用') + (m.registered ? '　Ctrl+Alt+D 粘贴' : '　Ctrl+Alt+D 被占用') + '　Esc 取消或最小化';
      }
    } else if (m.cmd === 'search') {
      busy = false;
      $('search').disabled = false;
      if (m.ticket === ticket) showQuote(m.error ? {error:m.error} : m.result);
    } else if (loading.delete(m.cmd)) {
      try {
        if (m.error) throw Error(m.error);
        applyData(m.cmd,m.data);
        fetched.add(m.cmd);
      } catch {
        fetched.delete(m.cmd);
        if (m.cmd === 'guides' && view === 'bd') error('更新失败，已保留可用索引，请稍后重试。');
      }
      if (m.cmd === 'guides') { $('refresh').disabled = false; drawGuides(); }
      else if (!['leagues','items','stats'].some(k => loading.has(k))) {
        $('reload').disabled = false;
        $('source').textContent = ['leagues','items','stats'].every(k => fetched.has(k)) ? '赛季与词缀已同步' : '部分数据未同步，请核对条件';
      }
    }
  });
  send('ready');
} else {
  $('paste').classList.add('primary');
  $('paste').title = '粘贴装备文字';
  $('reload').hidden = $('search').hidden = $('refresh').hidden = true;
  $('source').textContent = '浏览器模式 · 请核对赛季后打开网页市集';
}
setSeasons(saved('seasons',['瓦尔克拉斯征服者','瓦尔克拉斯征服者（专家）','永久','永久（专家）']));
useItem(sample,true);
