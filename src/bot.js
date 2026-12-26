// выполняется только на funpay.com, в сессии своего аккаунта
if (location.hostname === 'funpay.com') {
  const post = o => window.ipc.postMessage(JSON.stringify(o));
  const page = async u => {
    const r = await fetch(u, {credentials: 'include'});
    if (!r.ok) throw new Error(u + ': ' + r.status);
    return new DOMParser().parseFromString(await r.text(), 'text/html');
  };
  const app = d => JSON.parse(d.body.dataset.appData || '{}');
  const ajax = async (u, f) => (await fetch(u, {method: 'POST', credentials: 'include',
    headers: {'x-requested-with': 'XMLHttpRequest'}, body: new URLSearchParams(f)})).json();
  const text = (e, s) => (e.querySelector(s)?.textContent || '').trim();
  let busy = false;
  window.pbTick = async () => {
    if (busy) return; busy = true;
    try {
      const c = await page('/chat/');
      if (!+app(c).userId) throw new Error('нет входа в аккаунт');
      const o = await page('/orders/trade');
      post({k: 'data',
        chats: [...c.querySelectorAll('a.contact-item')].map(e => ({id: e.dataset.id, msg: e.dataset.nodeMsg,
          name: text(e, '.media-user-name'), last: text(e, '.contact-item-message')})),
        orders: [...o.querySelectorAll('a.tc-item')].map(e => ({id: text(e, '.tc-order'), paid: e.classList.contains('info'),
          title: text(e, '.order-desc > div'), buyer: text(e, '.media-user-name')}))});
    } catch (e) { post({k: 'log', t: 'Ошибка: ' + e.message}); }
    finally { busy = false; }
  };
  window.pbSay = async m => {
    let ok = false;
    try {
      const token = app(await page('/chat/'))['csrf-token'];
      const r = await ajax('/runner/', {objects: '[]', csrf_token: token,
        request: JSON.stringify({action: 'chat_message', data: {node: m.chat, last_message: -1, content: m.text}})});
      ok = !!r.response && !r.response.error;
    } catch (e) {}
    post({k: 'sent', ok, note: m.note});
  };
  window.pbRaise = async () => {
    try {
      const home = await page('/chat/'), id = +app(home).userId;
      if (!id) return;
      const me = await page('/users/' + id + '/'), done = new Set();
      const nodes = new Set([...me.querySelectorAll('.offer-list-title a[href*="/lots/"]')]
        .map(a => a.href.match(/lots\/(\d+)/)?.[1]).filter(Boolean));
      for (const n of nodes) {
        const b = (await page('/lots/' + n + '/trade')).querySelector('.js-lot-raise');
        if (!b || done.has(b.dataset.game)) continue;
        done.add(b.dataset.game);
        const f = [['game_id', b.dataset.game], ['node_id', b.dataset.node]];
        let r = await ajax('/lots/raise', f);
        if (r.modal) {
          const m = new DOMParser().parseFromString(r.modal, 'text/html');
          m.querySelectorAll('input[type=checkbox]').forEach(x => f.push(['node_ids[]', x.value]));
          r = await ajax('/lots/raise', f);
        }
        post({k: 'log', t: 'Поднятие: ' + (r.msg || (r.error ? 'не вышло' : 'готово'))});
        await new Promise(s => setTimeout(s, 3000));
      }
    } catch (e) { post({k: 'log', t: 'Поднятие, ошибка: ' + e.message}); }
  };
}

// пульт: данные и действия для окна программы
if (location.hostname === 'funpay.com') window.pbDo = async m => {
  const post = o => window.ipc.postMessage(JSON.stringify({k: 'ui', a: m.a, id: m.id, ...o}));
  const page = async u => {
    const r = await fetch(u, {credentials: 'include'});
    if (!r.ok) throw new Error(u + ': ' + r.status);
    return new DOMParser().parseFromString(await r.text(), 'text/html');
  };
  const ajax = async (u, f) => (await fetch(u, {method: 'POST', credentials: 'include',
    headers: {'x-requested-with': 'XMLHttpRequest'}, body: new URLSearchParams(f)})).json();
  const text = (e, s) => (e.querySelector(s)?.textContent || '').trim();
  const app = d => JSON.parse(d.body.dataset.appData || '{}');
  const form = async () => (await page('/lots/offerEdit?offer=' + encodeURIComponent(m.id))).querySelector('form.form-offer-editor');
  try {
    const home = await page('/chat/'), me = +app(home).userId;
    if (!me) throw new Error('Войдите: нажмите на аккаунт вверху и авторизуйтесь на FunPay');
    if (m.a === 'chats') post({list: [...home.querySelectorAll('a.contact-item')].map(e => ({id: e.dataset.id,
      name: text(e, '.media-user-name'), last: text(e, '.contact-item-message'), unread: e.classList.contains('unread')}))});
    if (m.a === 'history') {
      let who = '';
      const d = await page('/chat/?node=' + encodeURIComponent(m.id));
      post({list: [...d.querySelectorAll('.chat-msg-item')].map(e => {
        who = text(e, '.chat-msg-author-link') || who;
        return {who, text: text(e, '.chat-msg-text') || (e.querySelector('.chat-img-link') ? '[картинка]' : '')};
      }).slice(-30)});
    }
    if (m.a === 'orders') post({list: [...(await page('/orders/trade')).querySelectorAll('a.tc-item')].map(e => ({
      id: text(e, '.tc-order'), title: text(e, '.order-desc > div'), buyer: text(e, '.media-user-name'),
      status: text(e, '.tc-status'), price: text(e, '.tc-price'), paid: e.classList.contains('info')}))});
    if (m.a === 'refund') {
      const r = await ajax('/orders/refund', {csrf_token: app(home)['csrf-token'], id: m.id.replace('#', '')});
      post({msg: r.error ? 'Возврат не прошёл: ' + (r.msg || r.error) : 'Возврат по заказу ' + m.id + ' выполнен'});
    }
    if (m.a === 'lots') {
      const prof = await page('/users/' + me + '/'), key = 'pbNodes' + me;
      // запоминаем разделы, чтобы выключенные лоты не пропадали
      const nodes = new Set(JSON.parse(localStorage.getItem(key) || '[]'));
      prof.querySelectorAll('.offer-list-title a[href*="/lots/"]').forEach(a => {
        const n = a.getAttribute('href').match(/lots\/(\d+)/)?.[1]; if (n) nodes.add(n); });
      localStorage.setItem(key, JSON.stringify([...nodes]));
      const list = [];
      for (const n of nodes) (await page('/lots/' + n + '/trade')).querySelectorAll('a.tc-item[data-offer]').forEach(e =>
        list.push({id: e.dataset.offer, title: text(e, '.tc-desc-text'), price: text(e, '.tc-price'), off: e.classList.contains('warning')}));
      post({list});
    }
    if (m.a === 'lot' || m.a === 'save') {
      const f = await form();
      if (!f) throw new Error('Не удалось открыть лот');
      const d = new FormData(f);
      if (m.a === 'lot') return post({price: d.get('price'), active: d.has('active')});
      d.set('price', m.price);
      if (m.active) d.set('active', 'on'); else d.delete('active');
      const r = await ajax('/lots/offerSave', d);
      post({msg: r.done ? 'Лот сохранён' : 'Лот не сохранён: ' + (r.error || JSON.stringify(r.errors))});
    }
  } catch (e) { post({msg: e.message}); }
};
