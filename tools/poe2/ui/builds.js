'use strict';

// 踩蘑菇国服资料站的攻略索引。只保留原帖 ID 与简短检索词，正文在来源站阅读。
const picks = [
  [2151580,'通用','0.3 全职业开荒攻略'], [2171512,'通用','不限升华电球终局'],
  [2266492,'游侠','国际服参考 · 锐眼与亚马逊闪电箭转电矛开荒'], [2544531,'游侠','锐眼冰射开荒与进阶'],
  [2266544,'女巫','0.4 从零开始召唤开荒'], [2551358,'女巫','1.0 驱炎使间歇冰泉与苦涩死亡'],
  [2537231,'魔巫','女巫或魔巫空手开荒'], [2541809,'战士','战争使者破甲战吼'],
  [2555918,'战士','双服半自动盾墙全流程'], [2546026,'佣兵','1.0 从开荒到异界'],
  [2265225,'行者','0.4 祈求者白僧开荒'], [2552056,'行者','黑僧夏乌拉之捷'],
  [2536095,'女猎手','国服电矛与爆炸矛开荒'], [2540468,'女猎手','仪祭师旋风斩开荒'],
  [2548577,'德鲁伊','1.0 萨满火闪打'], [2552211,'决斗者','武器大师剔骨生存优化'],
  [2551844,'暗影','1.0 潜行者灵体穿刺陷阱']
].map(([id,job,title]) => ({id:String(id),job,title}));

function readGuides(html) {
  const rows = [];
  for (const block of html.split(/<div\s+class="job-info(?:\s+[^"]*)?"\s+data-job=/).slice(1)) {
    const job = block.match(/<span[^>]*>([^<>]{1,12})攻略指引<\/span>/)?.[1];
    if (!job) continue;
    for (const match of block.split('<!--')[0].matchAll(/href="https:\/\/www\.caimogu\.cc\/post\/(\d+)\.html"[^>]*>\s*<div class="title">([^<>]+)<\/div>/g)) {
      const title = match[2].replaceAll('&nbsp;',' ').replaceAll('&mdash;','—').replaceAll('&middot;','·').replaceAll('&amp;','&').replaceAll('&rarr;','→');
      rows.push({job,id:match[1],title});
    }
  }
  if (!rows.length) throw Error('攻略站暂时无法解析，已保留本地索引。');
  return rows;
}

function searchGuides(rows, job, keyword) {
  const synonyms = [['僧侣','行者','武僧'],['女猎人','女猎手'],['锐眼','deadeye'],['闪电箭','电箭','电弓','lightningarrow'],['闪电长矛','电矛','雷矛'],['祈求者','白僧'],['黑僧','夏乌拉'],['血法','命源法师'],['巫女','女巫'],['女术士','魔巫'],['驱炎使','浴火师'],['爆炸箭','瓦斯箭','瓦斯之箭']];
  const terms = keyword.toLowerCase().trim().split(/\s+/).map(t => synonyms.find(list => list.includes(t)) || [t]);
  const found = new Set();
  return rows.filter(row => {
    if ((job && job !== row.job) || found.has(row.id)) return false;
    const line = (row.job + ' ' + row.title).toLowerCase().replace(/\s+/g,'');
    if (!terms.every(group => group.some(t => line.includes(t)))) return false;
    found.add(row.id);
    return true;
  });
}

if (typeof module !== 'undefined') module.exports = {picks,readGuides,searchGuides};
