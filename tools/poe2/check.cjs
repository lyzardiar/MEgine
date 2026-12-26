'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const {normalizeOcr, parseItem, tradeIdentity, statIndex, matchStats, tradeQuery, tradeUrl, summarize, parsePrices} = require('./ui/core');
const {picks,readGuides,searchGuides} = require('./ui/builds');
const findListings = require('./trade');
const weapon = [
  '物品类别：弓','稀有度：稀有','核验长弓','双弦弓','--------','品质: +20%',
  '物理伤害: 100-200 (augmented)','元素伤害：10–40 (augmented)，1-49','每秒攻击次数: 1.60 (augmented)',
  '--------','物品等级: 82','--------','物理伤害提高 130%','攻击速度提高 15%','附加 12 - 20 物理伤害'
].join('\r\n');

test('国服多段元素只计面板，不重复计算品质、点伤和增伤',() => {
  const item = parseItem(weapon);
  assert.equal(item.total,320);
  assert.deepEqual(item.damage.map(d => d.dps),[240,80]);
  assert.deepEqual(item.stats,{aps:1.6,ilvl:82});
  assert.deepEqual(tradeIdentity(item,[]),{type:'双弦弓',name:'',rarity:'rare'});
});

test('分别列出的火冰电和混沌伤害，保留小数攻速',() => {
  const item = parseItem('火焰伤害: 10至20\n冰冷伤害: 5~15\n闪电伤害: 1-9\n混沌伤害: 20-40\n每秒攻击次数: 1.25');
  assert.deepEqual(item.damage.map(d => d.dps),[37.5,37.5]);
  assert.equal(item.total,75);
  assert.equal(parseItem('Fire Damage: 4-8\nElemental Damage: 10-30\nAttacks per Second: 2').total,40);
});

test('黯焰战弩小数面板按物理和火焰合计，装填时间仅用于上限筛选',() => {
  const item = parseItem('稀 有 度：一 般\r黯焰战弩\r--------\r物理伤害: 11.7-66.95\r火焰伤害: 6.3-36.05\r暴击率: 5%\r每秒攻击次数: 1.5\r装填时间: 0.85 秒');
  assert.equal(item.total,90.75);
  assert.equal(item.rarity,'normal');
  assert.deepEqual(item.stats,{crit:5,aps:1.5,reload_time:0.85});
  const panel = Object.entries(item.stats).map(([id,value])=>({id,value}));
  const {query} = tradeQuery({...tradeIdentity(item,[]),metric:'dps',min:'80',panel});
  assert.deepEqual(query.filters.equipment_filters.filters,{dps:{min:80},crit:{min:5},aps:{min:1.5},reload_time:{max:0.85}});
  assert.equal(query.filters.misc_filters,undefined);
});

test('防具按勾选的护甲、格挡、结界和腐化查询，空值不会变成有效价格条件',() => {
  const item = parseItem('稀有度: 稀有\n核验重盾\n朽木塔盾\n--------\n格挡几率: 26%\n护甲: 18\n符文结界: 19\n--------\n已腐化');
  assert.equal(item.total,null);
  assert.deepEqual(item.stats,{block:26,ar:18,ward:19});
  const opts = {...tradeIdentity(item,[]),corrupted:String(item.corrupted)};
  const {filters} = tradeQuery({...opts,panel:[{id:'block',value:25},{id:'ward',value:'17'}]}).query;
  assert.deepEqual(filters.equipment_filters.filters,{block:{min:25},ward:{min:17}});
  assert.equal(filters.misc_filters.filters.corrupted.option,'true');
  assert.equal(tradeQuery({...opts,corrupted:'false'}).query.filters.misc_filters.filters.corrupted.option,'false');
  assert.equal(tradeQuery(opts).query.filters.equipment_filters,undefined);
  for (const entry of [{id:'ar',value:''},{id:'block',value:-1},{id:'other',value:40}]) assert.throws(()=>tradeQuery({...opts,panel:[entry]}));
});

test('缺少攻速、零攻速与非武器不会显示虚构的 DPS',() => {
  for (const rate of ['','0','10%']) assert.equal(parseItem('物理伤害: 1-10\n每秒攻击次数: '+rate).total,null);
  const armour = parseItem('稀有度: 魔法\n防御之皮革背心\n--------\n护甲值: 180\n能量护盾: 25\n--------\n+80 生命上限');
  assert.equal(armour.total,null);
  assert.equal(armour.stats.es,25);
  assert.equal(tradeIdentity(armour,['皮革背心']).type,'皮革背心');
});

test('拒绝无关文本、倒置区间、混合物品和不完整区间',() => {
  for (const value of ['普通聊天', '物理伤害: 100-40',weapon+'\n'+weapon,weapon.replace('1-49','1-'), 'a'.repeat(24001)]) assert.throws(() => parseItem(value));
});

const scan = raw => parseItem(normalizeOcr(raw),true);
test('截图保留底材与词缀，未识别稀有度时不限制市集',() => {
  const item = scan('暮 色 破 风\n双 弦 弓\n弓 类\n品 质 ： +20％\n物 理 伤 害 ： 124 一 236\n元素伤害 18 _ 42 ， 8 · 72\n混沌伤害：12-28\n每 秒 攻 击 次 数 ： 1 ， 60\n物 理 伤 害 提 高 128 ％');
  assert.equal(item.name,'暮色破风');
  assert.equal(item.total,432);
  assert.deepEqual(item.mods,['物理伤害提高128%']);
  const {query} = tradeQuery(tradeIdentity(item,[]));
  assert.equal(query.type,'双弦弓');
  assert.equal(query.filters.type_filters,undefined);
});

test('截图正确区分战弩小数、区间和装填时间',() => {
  const item = scan('黯 焰 战 弩\n物 理 伤 害 ： 1 1 ． 7 - 66 ． 95\n火 焰 伤 害 ： 6 ． 3 - 36 ． 05\n每 秒 攻 击 次 数 ： 1 ． 50\n装 壇 时 间 ： 0 ． 85 秒');
  assert.equal(item.type,'黯焰战弩');
  assert.equal(item.total,90.75);
  assert.equal(item.stats.reload_time,0.85);
});

test('无稀有度的盾牌截图保留腐化、护甲、格挡和结界',() => {
  const item = scan('核 验 重 盾\n朽 木 塔 盾\n护 甲 ． 218\n格 挡 几 率 ： 26 ％\n符 文 结 界 ： 19\n需 求 ： 等 级 1 3\n已 腐 化');
  assert.equal(item.type,'朽木塔盾');
  assert.equal(item.total,null);
  assert.equal(item.corrupted,true);
  assert.deepEqual(item.stats,{ar:218,block:26,ward:19});
});

test('截图发现分隔符歧义、疑似漏点、漏行或异常数值时需要校对',() => {
  const text = '双弦弓\n物理伤害：100一200\n元素伤害：10-40，1-49\n每秒攻击次数：1.60';
  for (const rate of ['160','16','1丐0','0','1.6%','']) assert.throws(() => scan(text.replace('1.60',rate)));
  for (const value of ['10.40','40-10','10-','10-40-50']) assert.throws(() => scan(text.replace('10-40',value)),/区间/);
  assert.throws(() => scan(text.replace('元素伤害','元素翟軎')),/伤害类型/);
  assert.throws(() => scan('每秒攻击次数：1.60'),/伤害区间/);
  assert.equal(scan(text).total,320);
});

test('同名词缀区分武器局部与全局，排除多值模糊匹配',() => {
  const index = statIndex([{id:'explicit',entries:[
    {id:'explicit.stat_681332047',text:'攻击速度提高 #%'},
    {id:'explicit.stat_210067635',text:'攻击速度提高 #% (区域)'},
    {id:'explicit.stat_3299347043',text:'# 生命上限'},
    {id:'explicit.stat_1940865751',text:'附加 # - # 物理伤害'}
  ]}]);
  assert.deepEqual(matchStats(parseItem(weapon).mods,index,true).map(m=>m.id),['explicit.stat_210067635']);
  assert.deepEqual(matchStats(['攻击速度提高 10%','+100 生命上限'],index).map(m=>m.id),['explicit.stat_681332047','explicit.stat_3299347043']);
});

test('传奇名、底材、赛季、词缀与通货正确传入国服即时购买查询',() => {
  const item = parseItem('稀有度: 传奇\n冥使之弦\n双弦弓\n--------\n物理伤害: 10-30\n每秒攻击次数: 2');
  const body = tradeQuery({...tradeIdentity(item,[]),min:35,metric:'pdps',currency:'divine',stats:[{id:'explicit.stat_210067635',min:15}]});
  const url = new URL(tradeUrl('永久（专家）',body));
  assert.equal(url.origin,'https://poe.game.qq.com');
  assert.equal(decodeURIComponent(url.pathname),'/trade2/search/poe2/永久（专家）');
  const {query,sort} = JSON.parse(url.searchParams.get('q'));
  assert.equal(query.name,'冥使之弦');
  assert.equal(query.type,'双弦弓');
  assert.equal(query.status.option,'securable');
  assert.equal(query.filters.type_filters.filters.rarity.option,'unique');
  assert.equal(query.filters.trade_filters.filters.price.option,'divine');
  assert.equal(query.filters.equipment_filters.filters.pdps.min,35);
  assert.equal(query.stats[0].filters[0].value.min,15);
  assert.deepEqual(sort,{price:'asc'});
  assert.throws(()=>tradeQuery({type:'',name:''}));
  assert.throws(()=>tradeUrl('',body));
});

test('手动报价按通货独立统计，过滤无效数据，支持批量单价',() => {
  const prices = parsePrices('~price 3 divine\n一口价：12 崇高石\n~b/o 2/10 divine\n标价: 5 ex\n10 崇高石\n99 火焰伤害\n0 divine\n1/0 d');
  assert.deepEqual(summarize(prices),[
    {currency:'divine',values:[0.2,3],median:1.6},
    {currency:'exalted',values:[5,10,12],median:10}
  ]);
});

function response(data,status=200,headers={}) {
  return new Response(JSON.stringify(data),{status,headers});
}

test('一次查价只取前十个候选，过滤无标价挂单与卖家信息',async () => {
  const calls = [];
  const body = tradeQuery({type:'双弦弓',name:''});
  const price = {amount:12,currency:'exalted'};
  const result = await findListings('永久',body,async (path,options) => {
    calls.push([decodeURIComponent(path),options]);
    if (calls.length===1) return response({id:'ab2',total:30,result:Array.from({length:20},(_,i)=>'item'+i)});
    return response({result:[null,{listing:{account:'private'}},{listing:{price,account:'private'}}]});
  });
  assert.equal(calls.length,2);
  assert.equal(calls[0][0],'/api/trade2/search/poe2/永久');
  assert.equal(calls[0][1].method,'POST');
  assert.deepEqual(JSON.parse(calls[0][1].body),body);
  assert.equal(calls[1][0],'/api/trade2/fetch/item0,item1,item2,item3,item4,item5,item6,item7,item8,item9?query=ab2&realm=poe2');
  assert.deepEqual(result,{id:'ab2',total:30,prices:[price]});
});

test('空结果、登录失效、限流、无效返回均不产生假报价',async () => {
  const lookup = callback => findListings('永久',{},callback);
  assert.deepEqual(await lookup(()=>response({result:[]})),{total:0,prices:[]});
  await assert.rejects(lookup(()=>response({},401)),/登录/);
  assert.deepEqual(await lookup(()=>response({},429,{'Retry-After':32})),{cooldown:32});
  await assert.rejects(lookup(()=>response({result:['../'],id:'abc'})),/格式/);
  await assert.rejects(lookup(()=>response({})),/挂单/);
});

test('BD 兼容当前选中职业，剔除非来源链接，按职业与多关键词去重',() => {
  const source = '<div class="job-info active" data-job="4"><span>女巫攻略指引</span><a href="https://www.caimogu.cc/post/123.html" class="item"><div class="title">驱炎使 召唤 开荒</div></a>';
  const rows = readGuides(source);
  assert.equal(rows[0].job,'女巫');
  assert.throws(()=>readGuides(source.replace('www.caimogu.cc','other.example')));
  assert.equal(searchGuides([...rows,...rows],'女巫','召唤 浴火师').length,1);
  assert.equal(searchGuides(rows,'游侠','开荒').length,0);
  assert.equal(searchGuides(picks,'游侠','电弓 开荒')[0].id,'2266492');
});
