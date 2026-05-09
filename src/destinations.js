// ============================================================
// file-transfer/src/destinations.js - 目标管理面板 v2 (Tauri)
// ============================================================

const { invoke } = window.__TAURI__?.core || {};

const $ = (sel) => document.querySelector(sel);
const destList = $('#destList');
const destEmpty = $('#destEmpty');
const addMenu = $('#addMenu');
const modalOverlay = $('#modalOverlay');

let destinations = [];
let selectedIndex = -1;
let editingId = null;

const typeIcons = { local: '🌐', ftp: '📁', sftp: '🔒', webdav: '☁️', smb: '🖥️' };
const typeLabels = { local: '本地IP', ftp: 'FTP', sftp: 'SFTP', webdav: 'WebDAV', smb: 'SMB' };
const defaultPorts = { local: 34567, ftp: 21, sftp: 22, webdav: 80, smb: 445 };

// ---- 主题 ----
function applyTheme(theme) {
  document.documentElement.setAttribute('data-theme', theme);
  localStorage.setItem('theme', theme);
}

// ---- 初始化 ----
async function init() {
  // 同步主题
  applyTheme(localStorage.getItem('theme') || 'dark');
  window.addEventListener('storage', (e) => {
    if (e.key === 'theme' && e.newValue) {
      document.documentElement.setAttribute('data-theme', e.newValue);
    }
  });

  $('#btnDestClose').addEventListener('click', () => invoke('dest_window_close'));
  $('#btnAddDest').addEventListener('click', toggleAddMenu);
  $('#btnDeleteDest').addEventListener('click', deleteSelected);
  $('#btnEditDest').addEventListener('click', editSelected);
  $('#btnSetDefault').addEventListener('click', setDefaultSelected);
  $('#btnModalCancel').addEventListener('click', closeModal);
  $('#btnModalSave').addEventListener('click', saveModal);
  const btnBrowse = $('#btnBrowseKey');
  if (btnBrowse) btnBrowse.addEventListener('click', browseKeyFile);

  // 菜单项
  document.querySelectorAll('.add-menu-item').forEach(item => {
    item.addEventListener('click', () => {
      const type = item.dataset.type;
      addMenu.style.display = 'none';
      openModal(type);
    });
  });

  // 认证方式切换
  const authPwd = $('#authPassword');
  const authKey = $('#authKeyfile');
  if (authPwd) authPwd.addEventListener('change', () => {
    const pr = $('#passwordRow'); const kr = $('#keyfileRow');
    if (pr) pr.style.display = 'flex'; if (kr) kr.style.display = 'none';
  });
  if (authKey) authKey.addEventListener('change', () => {
    const pr = $('#passwordRow'); const kr = $('#keyfileRow');
    if (pr) pr.style.display = 'none'; if (kr) kr.style.display = 'flex';
  });

  // 类型切换 (表单中可能没有这个元素，安全检查)
  const formType = $('#formType');
  if (formType) formType.addEventListener('change', onTypeChange);

  // 点击外部关闭菜单
  document.addEventListener('click', (e) => {
    if (!e.target.closest('.add-menu-wrap')) {
      addMenu.style.display = 'none';
    }
  });

  await loadDestinations();
}

async function loadDestinations() {
  try {
    destinations = await invoke('get_destinations');
  } catch (err) {
    console.error('[Dest] load error:', err);
    destinations = [];
  }
  renderList();
}

function renderList() {
  destList.querySelectorAll('.dest-item').forEach(el => el.remove());
  if (destinations.length === 0) { destEmpty.style.display = 'flex'; return; }
  destEmpty.style.display = 'none';

  for (let i = 0; i < destinations.length; i++) {
    const d = destinations[i];
    const row = document.createElement('div');
    row.className = 'dest-item' + (i === selectedIndex ? ' selected' : '') + (d.is_default ? ' default' : '');
    row.dataset.index = i;

    const icon = document.createElement('div');
    icon.className = 'dest-icon';
    icon.textContent = typeIcons[d.type] || '❓';

    const name = document.createElement('div');
    name.className = 'dest-name';
    name.textContent = d.name;

    // 如果是默认目标，添加默认标记
    if (d.is_default) {
      const defaultMark = document.createElement('span');
      defaultMark.className = 'default-mark';
      defaultMark.textContent = '⭐';
      defaultMark.title = '默认目标';
      name.appendChild(defaultMark);
    }

    const url = document.createElement('div');
    url.className = 'dest-url';
    url.textContent = buildUrl(d);

    row.appendChild(icon);
    row.appendChild(name);
    row.appendChild(url);
    row.addEventListener('click', () => { selectedIndex = i; renderList(); });
    row.addEventListener('dblclick', () => { selectedIndex = i; editSelected(); });
    destList.appendChild(row);
  }
}

function buildUrl(d) {
  if (d.type === 'local') return `${d.host}:${d.port}`;
  const user = d.user ? `${encodeURIComponent(d.user)}:${encodeURIComponent(d.pass || '')}@` : '';

  let protocol = d.type;
  if (d.type === 'webdav') {
    protocol = d.port === 443 ? 'https' : 'http';
  } else if (d.type === 'ftp' && d.tls && d.tls !== 'none') {
    protocol = 'ftps';
  }

  if (d.type === 'smb') {
    return `smb://${user}${d.host}:${d.port}/${d.share || ''}${d.path || '/'}`;
  }

  return `${protocol}://${user}${d.host}:${d.port}${d.path || '/'}`;
}

function toggleAddMenu() {
  addMenu.style.display = addMenu.style.display === 'none' ? 'block' : 'none';
}

async function deleteSelected() {
  if (selectedIndex < 0 || selectedIndex >= destinations.length) return;
  destinations = await invoke('delete_destination', { id: destinations[selectedIndex].id });
  selectedIndex = -1;
  renderList();
}

async function setDefaultSelected() {
  if (selectedIndex < 0 || selectedIndex >= destinations.length) return;
  const selectedDest = destinations[selectedIndex];

  try {
    if (selectedDest.is_default) {
      destinations = await invoke('set_default_destination', { id: '' });
    } else {
      destinations = await invoke('set_default_destination', { id: selectedDest.id });
    }
  } catch (err) {
    alert('设置默认失败: ' + (err?.message || err || '未知错误'));
    return;
  }

  renderList();
}

// ---- 编辑 ----
function editSelected() {
  if (selectedIndex < 0 || selectedIndex >= destinations.length) return;
  const d = destinations[selectedIndex];
  editingId = d.id;

  $('#modalIcon').textContent = typeIcons[d.type] || '❓';
  $('#modalTypeLabel').textContent = (typeLabels[d.type] || d.type).toUpperCase();

  $('#formName').value = d.name;
  $('#formHost').value = d.host || '';
  $('#formPort').value = d.port || defaultPorts[d.type] || 22;
  $('#formPath').value = d.path || '/';
  $('#formUser').value = d.user || '';
  $('#formPass').value = d.pass || '';
  $('#formKeyPath').value = d.key_path || '';

  if (d.auth_type === 'keyfile') {
    const ak = $('#authKeyfile'); const pr = $('#passwordRow'); const kr = $('#keyfileRow');
    if (ak) ak.checked = true;
    if (pr) pr.style.display = 'none';
    if (kr) kr.style.display = 'flex';
  } else {
    const ap = $('#authPassword'); const pr = $('#passwordRow'); const kr = $('#keyfileRow');
    if (ap) ap.checked = true;
    if (pr) pr.style.display = 'flex';
    if (kr) kr.style.display = 'none';
  }

  const lr = $('#loginRow'); const ar = $('#authRow');
  if (lr) lr.style.display = d.type === 'local' ? 'none' : 'flex';
  if (ar) ar.style.display = d.type === 'local' ? 'none' : 'flex';

  if (d.type === 'ftp') {
    if ($('#ftpConfig')) $('#ftpConfig').style.display = 'block';
    if ($('#ftpAnonymous')) $('#ftpAnonymous').parentElement.style.display = 'flex';
    if ($('#ftpAnonymous')) $('#ftpAnonymous').checked = d.anonymous || false;
    if ($('#ftpMode')) $('#ftpMode').value = d.ftp_mode || 'passive';
    if ($('#ftpTls')) $('#ftpTls').value = d.tls || 'none';
    if ($('#smbConfig')) $('#smbConfig').style.display = 'none';
  } else if (d.type === 'sftp') {
    if ($('#ftpConfig')) $('#ftpConfig').style.display = 'none';
    if ($('#ftpAnonymous')) $('#ftpAnonymous').parentElement.style.display = 'none';
    if ($('#smbConfig')) $('#smbConfig').style.display = 'none';
  } else if (d.type === 'smb') {
    if ($('#ftpConfig')) $('#ftpConfig').style.display = 'none';
    if ($('#ftpAnonymous')) $('#ftpAnonymous').parentElement.style.display = 'none';
    if ($('#smbConfig')) $('#smbConfig').style.display = 'block';
    if ($('#formShare')) $('#formShare').value = d.share || '';
    if ($('#formDomain')) $('#formDomain').value = d.domain || 'WORKGROUP';
  } else {
    if ($('#ftpConfig')) $('#ftpConfig').style.display = 'none';
    if ($('#ftpAnonymous')) $('#ftpAnonymous').parentElement.style.display = 'none';
    if ($('#smbConfig')) $('#smbConfig').style.display = 'none';
  }

  const lbl = $('#btnSaveLabel');
  if (lbl) lbl.textContent = 'Update';

  modalOverlay.style.display = 'flex';
}

// ---- 新增 ----
function openModal(type) {
  editingId = null;
  type = type || 'sftp';

  $('#modalIcon').textContent = typeIcons[type];
  $('#modalTypeLabel').textContent = typeLabels[type].toUpperCase();

  $('#formName').value = '';
  $('#formHost').value = '';
  $('#formPort').value = defaultPorts[type] || 22;
  $('#formPath').value = '/';
  $('#formUser').value = '';
  $('#formPass').value = '';
  $('#formKeyPath').value = '';

  $('#authPassword').checked = true;
  const pr = $('#passwordRow'); const kr = $('#keyfileRow');
  const lr = $('#loginRow'); const ar = $('#authRow');
  if (pr) pr.style.display = type === 'local' ? 'none' : 'flex';
  if (kr) kr.style.display = 'none';
  if (lr) lr.style.display = type === 'local' ? 'none' : 'flex';
  if (ar) ar.style.display = type === 'local' ? 'none' : 'flex';

  if (type === 'ftp') {
    if ($('#ftpConfig')) $('#ftpConfig').style.display = 'block';
    if ($('#ftpAnonymous')) $('#ftpAnonymous').parentElement.style.display = 'flex';
    if ($('#ftpAnonymous')) $('#ftpAnonymous').checked = false;
    if ($('#ftpMode')) $('#ftpMode').value = 'passive';
    if ($('#ftpTls')) $('#ftpTls').value = 'none';
    if ($('#smbConfig')) $('#smbConfig').style.display = 'none';
  } else if (type === 'sftp') {
    if ($('#ftpConfig')) $('#ftpConfig').style.display = 'none';
    if ($('#ftpAnonymous')) $('#ftpAnonymous').parentElement.style.display = 'none';
    if ($('#smbConfig')) $('#smbConfig').style.display = 'none';
  } else if (type === 'smb') {
    if ($('#ftpConfig')) $('#ftpConfig').style.display = 'none';
    if ($('#ftpAnonymous')) $('#ftpAnonymous').parentElement.style.display = 'none';
    if ($('#smbConfig')) $('#smbConfig').style.display = 'block';
    if ($('#formShare')) $('#formShare').value = '';
    if ($('#formDomain')) $('#formDomain').value = 'WORKGROUP';
  } else {
    if ($('#ftpConfig')) $('#ftpConfig').style.display = 'none';
    if ($('#ftpAnonymous')) $('#ftpAnonymous').parentElement.style.display = 'none';
    if ($('#smbConfig')) $('#smbConfig').style.display = 'none';
  }

  const lbl2 = $('#btnSaveLabel');
  if (lbl2) lbl2.textContent = 'Add';

  modalOverlay.style.display = 'flex';
}

function closeModal() { modalOverlay.style.display = 'none'; }

function onTypeChange() {}

async function browseKeyFile() {
  const result = await invoke('select_files');
  if (result && result.length > 0) {
    $('#formKeyPath').value = result[0].path;
  }
}

async function saveModal() {
  const name = $('#formName').value.trim();
  const host = $('#formHost').value.trim();
  const port = parseInt($('#formPort').value) || 22;
  const path = $('#formPath').value || '/';
  const user = $('#formUser').value;
  const pass = $('#formPass').value;
  const keyPath = $('#formKeyPath').value;
  const authType = $('#authPassword').checked ? 'password' : 'keyfile';

  if (!host) { alert('请输入主机地址'); return; }

  const typeLabel = $('#modalTypeLabel').textContent;
  const type = Object.entries(typeLabels).find(([k, v]) => v.toUpperCase() === typeLabel.toUpperCase())?.[0] || 'sftp';

  const displayName = name || `${typeLabels[type]} - ${host}`;

  let dest = { name: displayName, type, host, port, path, user, pass, keyPath, authType };

  if (type === 'ftp') {
    dest.anonymous = $('#ftpAnonymous') ? $('#ftpAnonymous').checked : false;
    dest.ftpMode = $('#ftpMode') ? $('#ftpMode').value : 'passive';
    dest.tls = $('#ftpTls') ? $('#ftpTls').value : 'none';
  } else if (type === 'sftp') {
    dest.tls = 'none';
  } else if (type === 'smb') {
    dest.share = $('#formShare') ? $('#formShare').value.trim() : '';
    dest.domain = $('#formDomain') ? $('#formDomain').value.trim() : 'WORKGROUP';
  }

  try {
    if (editingId) {
      destinations = await invoke('update_destination', { id: editingId, updates: dest });
    } else {
      destinations = await invoke('add_destination', { dest });
    }
  } catch (err) {
    alert('保存失败: ' + (err?.message || err || '未知错误'));
    return;
  }

  closeModal();
  renderList();
}

init().catch(err => {
  console.error('[Dest] init error:', err.message || err);
});
