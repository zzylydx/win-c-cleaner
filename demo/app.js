/* C 盘清理助手 — 产品概念 Demo
 * 所有数据为模拟数据，不会扫描或删除真实文件。
 */
(() => {
  'use strict';

  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

  const state = {
    freeGb: 36.4,
    totalGb: 150,
    lastScan: '2 分钟前'
  };

  const VIEW_META = {
    dashboard: { title: '仪表盘', sub: '安全、透明地释放 C 盘空间' },
    scan: { title: '扫描清理', sub: '只读扫描，审核后再执行' },
    large: { title: '大文件', sub: '发现大文件，但绝不默认勾选' },
    history: { title: '历史记录', sub: '每次清理都可审计、可回溯' },
    settings: { title: '设置', sub: '清理偏好、扫描范围与排除项' },
    safety: { title: '安全中心', sub: '哪些能删、哪些永远不碰' }
  };

  const CATALOG = {
    system: {
      group: 'safe', name: '系统临时文件', sub: 'Temp / CrashDumps / Windows 日志',
      size: 0.8, count: 32, icon: 'i-disk', color: 'blue-soft',
      note: '可直接重建；正在使用的文件会自动跳过'
    },
    browser: {
      group: 'safe', name: '浏览器缓存', sub: 'Chrome / Edge 的 Cache 与 Code Cache',
      size: 0.7, count: 2, icon: 'i-browser', color: 'violet-soft',
      note: '需先关闭浏览器；不影响 Cookie、密码和收藏'
    },
    dev: {
      group: 'safe', name: '开发工具缓存', sub: 'npm / pip / Yarn / Go / Gradle / JetBrains',
      size: 13.1, count: 1284, icon: 'i-code', color: 'teal-soft',
      note: '会重新生成或下载；IDE 配置与插件不动'
    },
    updater: {
      group: 'safe', name: '应用更新包', sub: 'Squirrel / electron-updater 旧安装包',
      size: 4.0, count: 16, icon: 'i-box', color: 'amber-soft',
      note: '保留更新器本身；近 30 天的更新包不动'
    },
    android: {
      group: 'review', name: 'Android 模拟器', sub: '示例 AVD 与用户数据',
      size: 9.3, count: 1, icon: 'i-app', color: 'amber-soft',
      note: '最后使用于 2020-10；删除后需要重新创建模拟器'
    },
    maven: {
      group: 'review', name: 'Maven 本地仓库', sub: '.m2\\repository',
      size: 8.3, count: 1, icon: 'i-box', color: 'amber-soft',
      note: '下次构建需联网重下；离线环境请保留'
    },
    winsxs: {
      group: 'review', name: 'WinSxS 组件备份', sub: 'DISM /StartComponentCleanup',
      size: 3.6, count: 1, icon: 'i-shield', color: 'gray-soft',
      note: '需管理员权限；可能被安全软件自保护拦截'
    },
    protectedDocs: {
      group: 'protected', name: '桌面 / 文档 / 下载', sub: 'C:\\Users\\demo\\Desktop · Documents · Downloads',
      size: 2.2, count: 128, icon: 'i-folder', color: 'gray-soft',
      note: '个人文件，只展示、不默认勾选'
    },
    protectedCache: {
      group: 'protected', name: 'ProgramData\\Package Cache', sub: '程序安装 / 修复缓存',
      size: 1.5, count: 1, icon: 'i-shield', color: 'gray-soft',
      note: '卸载和修复程序需要，禁止删除'
    },
    protectedBrowser: {
      group: 'protected', name: '浏览器 Cookie / 密码', sub: 'Chrome / Edge 登录数据',
      size: 4.0, count: 1, icon: 'i-browser', color: 'gray-soft',
      note: '只清缓存，不碰登录数据'
    }
  };

  const GROUP_META = {
    safe: { label: '推荐清理', desc: '可重新生成或下载，不影响账号与设置', pill: 'green' },
    review: { label: '需要你确认', desc: '可能包含你仍然需要的数据，默认不勾选', pill: 'amber' },
    protected: { label: '受保护 · 不会删除', desc: '系统与个人数据，不进入清理计划', pill: 'gray' }
  };

  const fmt = (gb) => {
    if (gb <= 0) return '0 B';
    if (gb < 1) return `${Math.round(gb * 1000)} MB`;
    return `${gb.toFixed(1)} GB`;
  };

  const fmtCount = (n) => n.toLocaleString('zh-CN');

  const toast = (() => {
    const el = $('#toast');
    let timer = null;
    return (msg, ms = 2600) => {
      el.textContent = msg;
      el.classList.add('show');
      clearTimeout(timer);
      timer = setTimeout(() => el.classList.remove('show'), ms);
    };
  })();

  /* ---------- 视图切换 ---------- */
  function switchView(name) {
    if (!VIEW_META[name]) return;
    $$('.view').forEach((v) => v.classList.toggle('active', v.id === `view-${name}`));
    $$('.nav-item').forEach((n) => n.classList.toggle('active', n.dataset.view === name));
    $('#pageTitle').textContent = VIEW_META[name].title;
    $('#pageSubtitle').textContent = VIEW_META[name].sub;
    window.scrollTo({ top: 0, behavior: 'smooth' });
  }

  /* ---------- 磁盘数字 ---------- */
  function updateDiskUi() {
    const used = state.totalGb - state.freeGb;
    const usedPct = Math.min(100, (used / state.totalGb) * 100);
    const freePct = Math.max(0, Math.min(100, (state.freeGb / state.totalGb) * 100));
    $('#freeGb').textContent = state.freeGb.toFixed(1);
    $('#usedGb').textContent = used.toFixed(1);
    $('#meterFill').style.width = `${usedPct.toFixed(1)}%`;
    $('#freePercent').textContent = `${Math.round(freePct)}%`;
    $('#donutArc').setAttribute('stroke-dasharray', `${(freePct / 100 * 452).toFixed(0)} 452`);
  }

  /* ---------- 审核弹窗 ---------- */
  let currentFilter = 'all';

  function renderReview(filter) {
    const keys = filter === 'all'
      ? Object.keys(CATALOG)
      : [filter].filter((k) => CATALOG[k]);

    if (!keys.length) return;

    const grouped = { safe: [], review: [], protected: [] };
    keys.forEach((k) => grouped[CATALOG[k].group].push({ key: k, ...CATALOG[k] }));

    const body = $('#reviewBody');
    body.innerHTML = '';

    ['safe', 'review', 'protected'].forEach((groupName) => {
      const items = grouped[groupName];
      if (!items.length) return;
      const meta = GROUP_META[groupName];
      const total = items.reduce((sum, i) => sum + i.size, 0);
      const count = items.reduce((sum, i) => sum + i.count, 0);

      const group = document.createElement('section');
      group.className = 'review-group';

      const head = document.createElement('div');
      head.className = 'review-group-head';
      head.innerHTML = `
        <div><span class="pill ${meta.pill}">${meta.label}</span><strong>${meta.desc}</strong></div>
        <span>${items.length} 类 · ${fmt(total)} · ${fmtCount(count)} 项</span>
      `;

      const rows = document.createElement('div');
      items.forEach((item) => {
        const row = document.createElement('label');
        row.className = `review-row${groupName === 'protected' ? ' protected' : ''}`;
        const checked = groupName === 'safe' ? 'checked' : '';
        const disabled = groupName === 'protected' ? 'disabled' : '';
        row.innerHTML = `
          <input type="checkbox" data-size="${item.size}" data-count="${item.count}" ${checked} ${disabled}>
          <span class="row-icon ${item.color}"><svg class="icon"><use href="#${item.icon}"></use></svg></span>
          <span class="review-copy"><strong>${item.name}</strong><span>${item.sub} · ${item.note}</span></span>
          <span class="review-size">${fmt(item.size)}</span>
        `;
        rows.appendChild(row);
      });

      group.appendChild(head);
      group.appendChild(rows);
      body.appendChild(group);
    });

    // 更新标题与摘要
    $('#reviewTitle').textContent = filter === 'all' ? '审核清理项' : `审核 · ${CATALOG[filter].name}`;
    updateSelection();
  }

  function updateSelection() {
    const checked = $$('#reviewBody input[type="checkbox"]:checked');
    let size = 0;
    let count = 0;
    checked.forEach((cb) => {
      size += Number(cb.dataset.size) || 0;
      count += Number(cb.dataset.count) || 0;
    });

    $('#selectedSize').textContent = fmt(size);
    $('#selectedCount').textContent = fmtCount(count);
    $('#afterFree').textContent = `${(state.freeGb + size).toFixed(1)} GB`;
    $('#confirmClean').textContent = size > 0 ? `开始清理（${fmt(size)}）` : '开始清理';
    $('#confirmClean').disabled = size <= 0;
    return { size, count };
  }

  function openReview(filter = 'all') {
    currentFilter = CATALOG[filter] || filter === 'all' ? filter : 'all';
    if (currentFilter !== 'all' && !CATALOG[currentFilter]) currentFilter = 'all';

    const modal = $('#reviewModal');
    modal.hidden = false;
    $('#reviewSuccess').hidden = true;
    $('#reviewFoot').hidden = false;
    $('#reviewBody').hidden = false;
    $('.review-summary').hidden = false;
    $('.modal-head').hidden = false;
    $('#confirmClean').disabled = false;
    $('#confirmClean').textContent = '开始清理';
    document.body.style.overflow = 'hidden';

    renderReview(currentFilter);
  }

  function closeReview() {
    $('#reviewModal').hidden = true;
    document.body.style.overflow = '';
  }

  function confirmCleanup() {
    const { size, count } = updateSelection();
    if (size <= 0) {
      toast('请先勾选要清理的项目');
      return;
    }

    const btn = $('#confirmClean');
    btn.disabled = true;
    btn.textContent = '正在清理…';

    setTimeout(() => {
      const toRecycle = $('#recycleToggle').checked;
      state.freeGb = Math.min(state.totalGb, state.freeGb + size);
      updateDiskUi();
      $('#lastScan').textContent = '刚刚';

      $('#reviewBody').hidden = true;
      $('#reviewFoot').hidden = true;
      $('.review-summary').hidden = true;
      $('.modal-head').hidden = true;
      $('#reviewSuccess').hidden = false;
      $('#successSize').textContent = fmt(size);
      $('#successCount').textContent = fmtCount(count);
      $('#reviewSuccess .success-stats > div:last-child strong').textContent = toRecycle ? '回收站' : '永久删除';

      if (!toRecycle) {
        toast('演示：永久删除需要二次输入确认，正式版不会一键执行');
      }
    }, 1500);
  }

  /* ---------- 扫描模拟 ---------- */
  let scanTimer = null;

  function runScan() {
    const modal = $('#scanModal');
    if (!modal.hidden) return;

    modal.hidden = false;
    document.body.style.overflow = 'hidden';

    const steps = [
      '正在读取系统临时文件…',
      '正在分析浏览器缓存…',
      '正在扫描开发工具缓存…',
      '正在检查应用更新包…',
      '正在识别大文件与旧安装包…',
      '正在校验受保护路径…'
    ];

    let progress = 0;
    $('#scanProgress').style.width = '0%';
    $('#scanPercent').textContent = '0%';
    $('#scanStep').textContent = steps[0];

    clearInterval(scanTimer);
    scanTimer = setInterval(() => {
      progress = Math.min(100, progress + Math.random() * 11 + 5);
      $('#scanProgress').style.width = `${progress.toFixed(0)}%`;
      $('#scanPercent').textContent = `${progress.toFixed(0)}%`;
      $('#scanStep').textContent = steps[Math.min(steps.length - 1, Math.floor(progress / 17))];

      if (progress >= 100) {
        clearInterval(scanTimer);
        scanTimer = null;
        setTimeout(() => {
          modal.hidden = true;
          document.body.style.overflow = '';
          state.lastScan = '刚刚';
          $('#lastScan').textContent = '刚刚';
          toast('扫描完成：18.6 GB 可安全清理，21.2 GB 需要你确认');
        }, 420);
      }
    }, 190);
  }

  function cancelScan() {
    clearInterval(scanTimer);
    scanTimer = null;
    $('#scanModal').hidden = true;
    document.body.style.overflow = '';
    toast('已取消扫描，未修改任何文件');
  }

  /* ---------- 大文件选择 ---------- */
  function updateLargeSummary() {
    const checks = $$('#view-large tbody input[type="checkbox"]');
    let mb = 0;
    let selected = 0;
    checks.forEach((cb) => {
      if (!cb.checked) return;
      selected += 1;
      const row = cb.closest('tr');
      const text = $('td.num', row)?.textContent || '0';
      const num = parseFloat(text) || 0;
      mb += /GB/i.test(text) ? num * 1024 : num;
    });

    const empty = $('.big-empty');
    if (!empty) return;
    const strong = $('strong', empty);
    const span = $('span', empty);
    if (selected === 0) {
      strong.textContent = '0 B';
      span.textContent = '勾选文件后显示可释放空间';
      $('.large-summary .pill').textContent = '未选择';
      $('.large-summary .pill').className = 'pill gray';
    } else {
      strong.textContent = mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${Math.round(mb)} MB`;
      span.textContent = `已选择 ${selected} 个文件，仅作展示`;
      $('.large-summary .pill').textContent = `已选 ${selected}`;
      $('.large-summary .pill').className = 'pill blue';
    }
  }

  /* ---------- 事件绑定 ---------- */
  document.addEventListener('click', (event) => {
    const viewEl = event.target.closest('[data-view]');
    if (viewEl) {
      event.preventDefault();
      switchView(viewEl.dataset.view);
      return;
    }

    const reviewEl = event.target.closest('[data-open-review]');
    if (reviewEl) {
      event.preventDefault();
      openReview(reviewEl.dataset.openReview || 'all');
      return;
    }

    const closeEl = event.target.closest('[data-close-review]');
    if (closeEl) {
      closeReview();
      return;
    }

    const demoEl = event.target.closest('[data-demo-action]');
    if (demoEl) {
      const action = demoEl.dataset.demoAction;
      if (action === 'open-folder') toast('演示模式：正式版会打开资源管理器并定位到该文件');
      else if (action === 'report') toast('演示模式：正式版会打开本次清理的详细报告');
      else if (action === 'export') toast('演示模式：正式版会导出 HTML / CSV 报告');
      else if (action === 'large-review') {
        const has = $$('#view-large tbody input[type="checkbox"]').some((c) => c.checked);
        toast(has ? '演示模式：正式版会把你选中的文件加入审核清单' : '请先勾选要审核的大文件');
      }
      return;
    }

    const switchEl = event.target.closest('.switch');
    if (switchEl) {
      switchEl.classList.toggle('on');
    }
  });

  $('#scanBtn').addEventListener('click', runScan);
  $('#scanBtn2').addEventListener('click', runScan);
  $('#cancelScan').addEventListener('click', cancelScan);
  $('#confirmClean').addEventListener('click', confirmCleanup);
  $('#recycleToggle').addEventListener('change', () => {
    if (!$('#recycleToggle').checked) {
      toast('永久删除需要二次输入确认，正式版不会默认开启');
    }
  });

  $('#reviewBody').addEventListener('change', (event) => {
    if (event.target.matches('input[type="checkbox"]')) updateSelection();
  });

  // 点击遮罩关闭
  $('#reviewModal').addEventListener('click', (event) => {
    if (event.target === $('#reviewModal')) closeReview();
  });
  $('#scanModal').addEventListener('click', (event) => {
    if (event.target === $('#scanModal')) cancelScan();
  });

  // Esc 关闭
  document.addEventListener('keydown', (event) => {
    if (event.key !== 'Escape') return;
    if (!$('#reviewModal').hidden) closeReview();
    else if (!$('#scanModal').hidden) cancelScan();
  });

  // 大文件全选 / 单选
  const largeHeadCheck = $('#view-large thead input[type="checkbox"]');
  if (largeHeadCheck) {
    largeHeadCheck.addEventListener('change', () => {
      $$('#view-large tbody input[type="checkbox"]').forEach((cb) => {
        cb.checked = largeHeadCheck.checked;
      });
      updateLargeSummary();
    });
  }
  $('#view-large tbody').addEventListener('change', (event) => {
    if (event.target.matches('input[type="checkbox"]')) updateLargeSummary();
  });

  // 扫描范围 checkbox 只做视觉演示
  $$('#view-scan .scan-scope-card input[type="checkbox"]').forEach((cb) => {
    cb.addEventListener('change', () => {
      toast(cb.checked ? '已加入扫描范围（演示）' : '已从扫描范围移除（演示）');
    });
  });

  // 初始化
  updateDiskUi();
  updateLargeSummary();

  // 便于评审：?demo=review / scan / success，?view=scan|large|history|settings|safety
  const params = new URLSearchParams(location.search);
  const demoParam = params.get('demo');
  const viewParam = params.get('view');
  if (viewParam) switchView(viewParam);
  if (demoParam === 'review') setTimeout(() => openReview('all'), 120);
  if (demoParam === 'scan') setTimeout(() => runScan(), 120);
  if (demoParam === 'success') {
    setTimeout(() => {
      openReview('all');
      setTimeout(confirmCleanup, 300);
    }, 120);
  }
})();
