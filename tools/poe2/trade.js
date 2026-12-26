'use strict';

// 在腾讯市集自己的 WebView 内执行。只向本地界面返回标价及公开查询编号。
async function findListings(league, body, request = fetch) {
  async function api(path, options) {
    const response = await request('/api/trade2/' + path, {redirect:'error', ...options, signal:AbortSignal.timeout(15000)});
    if (response.status === 401 || response.status === 403) throw Error('请在腾讯市集窗口完成登录和验证，再查询。');
    if (response.status === 429) {
      const wait = Number(response.headers.get('Retry-After'));
      return {cooldown:wait > 0 ? wait : 60};
    }
    if (response.status === 400) throw Error('市集未接受条件，请核对赛季、中文底材和传奇名称。');
    if (!response.ok) throw Error('市集请求失败（' + response.status + '），请稍后再试。');
    const data = await response.json();
    if (!Array.isArray(data.result)) throw Error('市集未返回挂单列表，请改用网页市集。');
    return data;
  }

  const found = await api('search/poe2/' + encodeURIComponent(league), {
    method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify(body)
  });
  if (found.cooldown) return {cooldown:found.cooldown};
  const id = found.id;
  const ids = found.result.slice(0,10);
  if (!ids.length) return {total:0, prices:[]};
  if (![id,...ids].every(k => typeof k === 'string' && /^[\w-]+$/.test(k))) throw Error('挂单格式已变化，请改用网页市集。');
  const page = await api('fetch/' + ids.join(',') + '?query=' + encodeURIComponent(id) + '&realm=poe2');
  if (page.cooldown) return {cooldown:page.cooldown};
  const prices = [];
  for (const entry of page.result) {
    const price = entry?.listing?.price;
    if (price?.amount > 0 && Number.isFinite(price.amount) && typeof price.currency === 'string') prices.push({amount:price.amount, currency:price.currency});
  }
  return {id,total:found.total ?? ids.length,prices};
}

if (typeof module !== 'undefined') module.exports = findListings;
