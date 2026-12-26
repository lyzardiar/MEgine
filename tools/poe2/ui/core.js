'use strict';

const rarityNames = {normal: '一般', magic: '魔法', rare: '稀有', unique: '传奇'};
const currencies = {exalted:'崇高石', divine:'神圣石', chaos:'混沌石', regal:'富豪石', vaal:'瓦尔宝珠', alch:'点金石', annul:'剥离石', aug:'增幅石', transmute:'蜕变石', mirror:'卡兰德的魔镜'};
const market = 'https://poe.game.qq.com/trade2';
const fields = {
  physical: ['物理伤害', '物理傷害', 'physical damage'],
  elemental: ['元素伤害', '元素傷害', 'elemental damage'],
  fire: ['火焰伤害', '火焰傷害', 'fire damage'],
  cold: ['冰霜伤害', '冰冷伤害', '冰冷傷害', 'cold damage'],
  lightning: ['闪电伤害', '閃電傷害', 'lightning damage'],
  chaos: ['混沌伤害', '混沌傷害', 'chaos damage'],
  aps: ['每秒攻击次数', '每秒攻击速度', '每秒攻擊次數', '每秒攻击', '每秒攻擊', 'attacks per second'],
  crit: ['暴击几率', '暴击率', '暴擊率', '暴擊機率', 'critical strike chance', 'critical hit chance'],
  reload_time: ['装填时间', '裝填時間', 'reload time'],
  ilvl: ['物品等级', '物品等級', 'item level'],
  ar: ['护甲', '护甲值', '護甲', 'armour'],
  ev: ['闪避', '闪避值', '閃避值', 'evasion rating'],
  es: ['能量护盾', '能量護盾', 'energy shield'],
  ward: ['符文结界', '符文結界', 'ward'],
  block: ['格挡几率', '格挡率', '格擋率', '格擋機率', 'chance to block', 'block chance'],
  spirit: ['精魂', 'spirit']
};
const panelNames = {aps:'每秒攻击次数',crit:'暴击几率',reload_time:'装填时间',ar:'护甲',ev:'闪避值',es:'能量护盾',ward:'符文结界',block:'格挡几率',spirit:'精魂'};
const units = {crit:'%',block:'%',reload_time:'秒'};
const labels = new Map(Object.entries(fields).flatMap(([key, names]) => names.map(n => [n, key])));
const rangeKeys = ['physical','elemental','fire','cold','lightning','chaos'];
const formatNumber = n => Number(n.toFixed(2)).toString();

// 中文 OCR 常把数字拆开，把短横线识别为汉字。保留有歧义的小数点，交给用户校对。
const ocrLabel = new RegExp('^(' + [...labels.keys(),'品质','需求','需要等级','等级'].sort((a,b) => b.length-a.length).join('|') + ')(?:[:.,]|(?=[+0-9]))(.*)$','i');
function normalizeOcr(raw) {
  const lines = raw.normalize('NFKC').split(/\r\n?|\n/).map(s => s.trim()).filter(Boolean);
  let split = -1;
  for (let i=0; i<lines.length; i++) {
    let line = lines[i].replace(/^[-—─一_]{3,}$/,'--------');
    if (/\p{Script=Han}/u.test(line)) line = line.replace(/\s+/g,'').replace(/^装[壇墳]时间/,'装填时间');
    const match = line.match(ocrLabel);
    if (match) {
      const [,label,rawValue] = match;
      const key = labels.get(label.toLowerCase());
      let value = rawValue.trim();
      if (rangeKeys.includes(key)) value = value.replace(/(\d)[一_·−‒‐](?=\d)/g,'$1-').replace(/[,、;]/g,', ');
      else if (key) value = value.replace(/(\d)[,·。](?=\d)/g,'$1.');
      line = label + ': ' + value;
    }
    if (split < 0 && (match || /^(-{3,}|需求|需要|未鉴定|已腐化|[+-]\d)/.test(line))) split = i;
    lines[i] = line;
  }
  if (split > 0) {
    const category = lines[split-1];
    if (split > 1 && !lines[split-2].includes(':') && /^(弓类?|弩类?|单手锤|双手锤|长杖|法杖|权杖|长棍|长矛|盾牌|胸甲|头盔|手套|鞋子|腰带|项链|戒指)$/.test(category)) lines[split-1] = '物品类别: ' + category;
    if (!lines[split].startsWith('---')) lines.splice(split,0,'--------');
  }
  return lines.join('\n');
}

function parseItem(raw, screenshot=false) {
  if (!raw || raw.length > 24000) throw Error('请粘贴一件装备的完整说明。');
  const text = raw.normalize('NFKC').replace(/\r\n?/g,'\n').replace(/<<[^>\n]+>>/g,'').trim();
  const blocks = text.split(/^\s*-{3,}\s*$/m).map(b => b.split('\n').map(s => s.trim()).filter(Boolean)).filter(b => b.length);
  const header = blocks[0] || [];
  const rarityLine = /^(?:物品)?(?:稀\s*有\s*度|稀有程度|rarity)\s*:\s*(.+)/i;
  if (blocks.flat().filter(s => rarityLine.test(s)).length > 1) throw Error('一次只能分析一件装备。');
  const kind = header.find(s => rarityLine.test(s))?.match(rarityLine)[1].replace(/\s/g,'').toLowerCase();
  const rarity = Object.keys(rarityNames).find(k => kind === k || kind === rarityNames[k]) ||
    ({普通:'normal',稀有物品:'rare',傳奇:'unique',独特:'unique',暗金:'unique'})[kind] || '';
  const names = header.filter(line => !line.includes(':') && !line.startsWith('{'));
  const type = names.at(-1) || '';
  const name = names.length > 1 ? names[0] : '';
  const stats = {}, ranges = {}, mods = [];
  for (const [i, block] of blocks.entries()) {
    for (const line of block) {
      const pair = line.match(/^([^:]+?)\s*:\s*(.+)$/);
      const key = pair && labels.get(pair[1].toLowerCase());
      if (!key) {
        if (screenshot && (/伤害\s*:/.test(line) || /:\s*\d+(?:\.\d+)?\s*[-一_·]\s*\d/.test(line))) throw Error('未识别伤害类型，请核对「' + line + '」。');
        if (i && !pair && !line.startsWith('{') && !/^(需求|需要|requirements|未鉴定|已腐化|corrupted|unidentified)$/i.test(line)) mods.push(line);
        continue;
      }
      if (key in stats || key in ranges) throw Error('发现重复面板属性，请只保留一件装备。');
      const value = pair[2].replace(/\([^)]*\)/g,'').trim();
      if (rangeKeys.includes(key)) {
        const hits = value.split(/[,、;]/).map(part => {
          const m = part.trim().match(/^(\d+(?:\.\d+)?)\s*(?:[-–—~至到]|to)\s*(\d+(?:\.\d+)?)$/i);
          if (!m || +m[1] > +m[2] || +m[2] > 1e8) throw Error('请核对「' + line + '」。伤害区间请用短横线连接，如 10-40。');
          return [+m[1], +m[2]];
        });
        ranges[key] = hits.reduce(([a,b],[x,y]) => [a+x,b+y], [0,0]);
      } else {
        const m = value.match(/^\+?(\d+(?:\.\d+)?)\s*(%|秒|s|seconds?)?$/i);
        if (screenshot && key === 'aps' && m && +m[1] >= 10) throw Error('每秒攻击次数异常，请核对小数点，如 1.60。');
        if (m && +m[1] <= 1e8 && (!m[2] || units[key] === (m[2] === '%' ? '%' : '秒'))) stats[key] = +m[1];
        else if (screenshot) throw Error('未识别数值，请核对「' + line + '」。');
      }
    }
  }
  const hasDamage = Object.keys(ranges).length > 0;
  if (screenshot && hasDamage && !stats.aps) throw Error('请补全攻速，如「每秒攻击次数: 1.60」。');
  if (screenshot && !hasDamage && stats.aps) throw Error('未识别伤害区间，请补全面板伤害，如「物理伤害: 100-200」。');
  if (!hasDamage && !(type && (Object.keys(stats).length || (blocks.length > 1 && (kind || mods.some(m => /[+-]\d/.test(m))))))) throw Error('未识别装备，请保留底材名称和面板属性，每行一项。');
  // 地区客户端可能同时提供元素合计和各属性行。合计优先，面板已包含品质和本地词缀。
  const parts = {physical:ranges.physical, elemental:ranges.elemental, chaos:ranges.chaos};
  if (!parts.elemental) {
    const elements = [ranges.fire,ranges.cold,ranges.lightning].filter(Boolean);
    if (elements.length) parts.elemental = elements.reduce(([a,b],[x,y]) => [a+x,b+y], [0,0]);
  }
  const damage = Object.entries(parts).filter(([,range]) => range).map(([key,[low,high]]) => {
    const mean = (low + high) / 2;
    return {key, low, high, mean, dps:stats.aps ? mean * stats.aps : null};
  });
  const total = damage.length && stats.aps ? damage.reduce((n,d) => n+d.dps,0) : null;
  return {name, type, rarity, stats, damage, total, mods, corrupted: /^(已腐化|已腐化的|corrupted)$/im.test(text)};
}

function tradeIdentity(item, catalog) {
  let {name,type,rarity} = item;
  if (rarity === 'magic') type = catalog.find(b => type.includes(b)) || type;
  return {name:rarity === 'unique' ? name : '', type, rarity};
}

function statIndex(groups) {
  const result = new Map();
  for (const group of groups) {
    for (const {id,text,option} of group.entries) {
      if (option || !/^(explicit|implicit|rune|fractured|enchant|crafted|desecrated)\.stat_\d+$/.test(id) || text.split('#').length !== 2) continue;
      const key = group.id + ':' + text.replace(/[\s+]/g,'');
      result.set(key, result.has(key) ? null : id);
    }
  }
  return result;
}

function matchStats(mods, index, weapon=false) {
  const result = new Map();
  for (const mod of mods) {
    const [plain,suffix] = mod.split('(');
    const group = ({implicit:'implicit',基底:'implicit',固定:'implicit',rune:'rune',符文:'rune',fractured:'fractured',enchant:'enchant',crafted:'crafted',desecrated:'desecrated'})[suffix?.split(')')[0]] || 'explicit';
    const value = plain.match(/[+-]?\d+(?:\.\d+)?/);
    if (!value || +value[0] <= 0) continue;
    const key = group + ':' + plain.replace(value[0],'#').replace(/[\s+]/g,'');
    const local = key + '(区域)';
    const id = index.get(weapon && index.has(local) ? local : key);
    if (id) result.set(id, {id, text:mod, min:+value[0]});
  }
  return [...result.values()];
}

function tradeQuery({type, name, rarity, metric, min, currency, stats=[], panel=[], corrupted}) {
  if (!type.trim() && !name.trim()) throw Error('请填写底材或传奇名称。');
  const filters = {};
  if (rarity) filters.type_filters = {filters:{rarity:{option:rarity}}};
  if (corrupted === 'true' || corrupted === 'false') filters.misc_filters = {filters:{corrupted:{option:corrupted}}};
  const equipment = {};
  if (min !== '' && min != null) {
    if (!(+min > 0 && Number.isFinite(+min))) throw Error('DPS 下限应大于零。');
    equipment[metric] = {min:+min};
  }
  for (const {id,value} of panel) {
    if (!Object.hasOwn(panelNames,id) || !(+value > 0 && Number.isFinite(+value))) throw Error('请填写有效的面板筛选值。');
    equipment[id] = id === 'reload_time' ? {max:+value} : {min:+value};
  }
  if (Object.keys(equipment).length) filters.equipment_filters = {filters:equipment};
  if (currency) filters.trade_filters = {filters:{price:{option:currency}}};
  const mods = stats.map(({id,min}) => {
    if (!(+min > 0 && Number.isFinite(+min))) throw Error('请填写有效的词缀下限。');
    return {id,value:{min:+min}};
  });
  const query = {status:{option:'securable'},stats:[{type:'and', filters:mods}],filters};
  if (type.trim()) query.type = type.trim();
  if (name.trim()) query.name = name.trim();
  return {query,sort:{price:'asc'}};
}

function tradeUrl(league, body, id) {
  if (!league.trim()) throw Error('请填写或选择国服赛季。');
  const suffix = id ? '/' + encodeURIComponent(id) : '?q=' + encodeURIComponent(JSON.stringify(body));
  return market + '/search/poe2/' + encodeURIComponent(league.trim()) + suffix;
}

function summarize(prices) {
  const groups = new Map();
  for (const {amount,currency} of prices) {
    if (!Number.isFinite(amount) || amount <= 0 || !currency) continue;
    if (!groups.has(currency)) groups.set(currency,[]);
    groups.get(currency).push(amount);
  }
  return [...groups].map(([currency, values]) => {
    values.sort((a,b) => a-b);
    const half = values.length >> 1;
    const median = values.length % 2 ? values[half] : (values[half-1] + values[half]) / 2;
    return {currency,values,median};
  });
}

function parsePrices(text) {
  const aliases = {ex:'exalted', div:'divine', c:'chaos', d:'divine', e:'exalted'};
  for (const [k,v] of Object.entries(currencies)) aliases[v] = k;
  const prices = [];
  for (const line of text.normalize('NFKC').toLowerCase().split('\n')) {
    const m = line.trim().match(/^(?:(?:一口价|标价|价格|售价|直接购买价格|price|buyout price|备注)\s*:?\s*)?(?:~(?:b\/o|price)\s*)?(\d+(?:\.\d+)?)(?:\s*\/\s*(\d+))?\s*([a-z]+|[\u4e00-\u9fff]+)$/);
    if (!m) continue;
    const currency = aliases[m[3]] || m[3];
    if (Object.hasOwn(currencies,currency)) prices.push({amount:+m[1]/+(m[2]||1), currency});
  }
  return prices;
}

if (typeof module !== 'undefined') module.exports = {normalizeOcr, parseItem, tradeIdentity, statIndex, matchStats, tradeQuery, tradeUrl, summarize, parsePrices};
