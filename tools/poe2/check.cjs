'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const {parseItem, tradeIdentity, statIndex, matchStats, tradeQuery, tradeUrl, summarize, parsePrices} = require('./ui/core');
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
