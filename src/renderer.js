// ============================================================
// file-transfer/src/renderer.js - Tauri 前端 v2.0
// ============================================================

// Use Tauri global API (window.__TAURI__) for non-bundled env
const { invoke } = window.__TAURI__?.core || {};
const { listen } = window.__TAURI__?.event || {};

// ---- API wrapper (matching old window.api interface) ----
const api = {
  selectFiles: () => invoke('select_files'),
  selectFolder: () => invoke('select_folder'),
  getLocalInfo: () => invoke('get_local_info'),
  changePort: (port) => invoke('change_port', { newPort: port }),
  scanLanDevices: () => invoke('scan_lan_devices'),
  getDestinations: () => invoke('get_destinations'),
  addDestination: (dest) => invoke('add_destination', { dest }),
  deleteDestination: (id) => invoke('delete_destination', { id }),
  updateDestination: (id, updates) => invoke('update_destination', { id, updates }),
  setDefaultDestination: (id) => invoke('set_default_destination', { id }),
  openDestManager: () => invoke('open_dest_manager'),
  sendFiles: (opts) => invoke('send_files', {
    targetIp: opts.targetIp || null,
    targetUrl: opts.targetUrl || null,
    files: opts.files,
    smbDomain: opts.smbDomain || null,
  }),
  cancelSend: () => invoke('cancel_send'),
  writeDebugLog: (msg) => invoke('write_debug_log', { msg }),
  validateDragFile: (fp) => invoke('validate_drag_file', { filePath: fp }),
  validateDragFolder: (fp, fn) => invoke('validate_drag_folder', { folderPath: fp, folderName: fn }),
  getPendingItems: () => invoke('get_pending_items'),
};

// ---- State ----
let files = [];
let selectedIndex = -1;
let isSending = false;
let destinations = [];
let sendCompleted = false;
let currentSendingIndex = -1;

// ---- DOM helpers ----
const $ = (sel) => document.querySelector(sel);
const targetSelect = $('#targetSelect');
const btnDestManager = $('#btnDestManager');
const btnScanLan = $('#btnScanLan');
const localInfo = $('#localInfo');
const localPort = $('#localPort');
const btnChangePort = $('#btnChangePort');
const fileList = $('#fileList');
const dropZone = $('#dropZone');
const btnAddFile = $('#btnAddFile');
const btnAddFolder = $('#btnAddFolder');
const btnRemove = $('#btnRemove');
const btnCancel = $('#btnCancel');
const btnSend = $('#btnSend');
const btnClearAll = $('#btnClearAll');
const receiveBar = $('#receiveBar');
const receiveFile = $('#receiveFile');
const receiveProgressFill = $('#receiveProgressFill');
const receivePercent = $('#receivePercent');

const tagLocal = $('#tagLocal');
const tagFtp = $('#tagFtp');
const tagSftp = $('#tagSftp');
const tagWebdav = $('#tagWebdav');
const tagSmb = $('#tagSmb');
const typeIcons = { local: '🌐', ftp: '📁', sftp: '🔒', webdav: '☁️', smb: '🖥️' };

// ---- Theme ----
const btnTheme = $('#btnTheme');
const sunSvg = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="5"/><line x1="12" y1="1" x2="12" y2="3"/><line x1="12" y1="21" x2="12" y2="23"/><line x1="4.22" y1="4.22" x2="5.64" y2="5.64"/><line x1="18.36" y1="18.36" x2="19.78" y2="19.78"/><line x1="1" y1="12" x2="3" y2="12"/><line x1="21" y1="12" x2="23" y2="12"/><line x1="4.22" y1="19.78" x2="5.64" y2="18.36"/><line x1="18.36" y1="5.64" x2="19.78" y2="4.22"/></svg>`;
const moonSvg = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 12.79A9 9 0 1111.21 3 7 7 0 0021 12.79z"/></svg>`;

function applyTheme(theme) {
  document.documentElement.setAttribute('data-theme', theme);
  localStorage.setItem('theme', theme);
  if (btnTheme) {
    btnTheme.innerHTML = theme === 'light' ? moonSvg : sunSvg;
    btnTheme.title = theme === 'light' ? '切换为深色模式' : '切换为浅色模式';
  }
}

if (btnTheme) {
  btnTheme.addEventListener('click', () => {
    const current = document.documentElement.getAttribute('data-theme') || 'dark';
    applyTheme(current === 'dark' ? 'light' : 'dark');
  });
}
applyTheme(localStorage.getItem('theme') || 'dark');

// ---- Event listeners (Tauri events) ----

async function setupEventListeners() {
  await listen('send-file-start', (e) => {
    const data = e.payload;
    currentSendingIndex = data.currentFile - 1;
    if (currentSendingIndex >= 0 && currentSendingIndex < files.length) {
      files[currentSendingIndex].status = '📤 发送中 0%';
      renderFileList();
    }
  });

  await listen('send-status', (e) => {
    const data = e.payload;
    if (sendCompleted) return;
    if (data.status === 'connecting') {
      // Connection is per-transfer, show on first file
      const idx = (data.currentFile || 1) - 1;
      if (idx >= 0 && idx < files.length) {
        files[idx].status = '🔗 ' + data.text;
        renderFileList();
      }
    } else if (data.status === 'connected') {
      const idx = (data.currentFile || 1) - 1;
      if (idx >= 0 && idx < files.length) {
        files[idx].status = '✅ 已连接';
        renderFileList();
      }
    } else if (data.status === 'success') {
      sendCompleted = true;
      files.forEach(f => { f.progress = 100; f.status = '✅ 完成'; });
      renderFileList();
      isSending = false;
      updateButtons();
    }
  });

  await listen('send-progress', (e) => {
    const data = e.payload;
    if (sendCompleted) return;
    const idx = (data.currentFile || 1) - 1;
    if (idx >= 0 && idx < files.length) {
      files[idx].progress = data.fileProgress || 0;
      if (data.fileProgress >= 100) {
        files[idx].status = '✅ 完成';
      } else {
        files[idx].status = '📤 发送中 ' + (data.fileProgress || 0) + '%';
      }
      renderFileList();
    }
  });

  await listen('send-complete', (e) => {
    const data = e.payload;
    files.forEach(f => {
      if (!f.status.startsWith('❌')) { f.progress = 100; f.status = '✅ 完成'; }
    });
    renderFileList();
    isSending = false;
    sendCompleted = true;
    updateButtons();
    const totalBytes = files.reduce((s, f) => s + f.size, 0);
    const totalSize = totalBytes > 1024 * 1024 ? (totalBytes / 1024 / 1024).toFixed(1) + ' MB' : (totalBytes / 1024).toFixed(1) + ' KB';
    document.title = '文件传输 - 完成 (' + files.length + '个文件, ' + totalSize + ')';
    setTimeout(() => {
      files = [];
      selectedIndex = -1;
      sendCompleted = false;
      dropZone.style.display = 'flex';
      document.title = '文件传输';
      renderFileList();
      updateButtons();
    }, 2000);
  });

  await listen('send-error', (e) => {
    const data = e.payload;
    const idx = data.currentFile ? (data.currentFile - 1) : currentSendingIndex;
    const errMsg = '❌ ' + (data.message || '发送失败');
    if (idx >= 0 && idx < files.length) {
      files[idx].status = errMsg;
    } else {
      // currentSendingIndex not set yet (error before file-start) — mark all pending files
      for (const f of files) {
        if (f.status.startsWith('⏳') || f.status.startsWith('🔗')) {
          f.status = errMsg;
        }
      }
    }
    renderFileList();
    isSending = false;
    updateButtons();
  });

  await listen('port-changed', (e) => {
    localPort.textContent = e.payload.port;
  });

  await listen('devices-updated', (e) => {
    buildTargetList(destinations, e.payload);
  });

  await listen('receive-progress', (e) => {
    const data = e.payload;
    receiveBar.style.display = 'flex';
    receiveFile.textContent = `${data.fileName} (${data.currentFile}/${data.totalFiles})`;
    receiveProgressFill.style.width = `${data.progress}%`;
    receivePercent.textContent = `${data.progress}%`;
  });

  await listen('receive-complete', (e) => {
    const data = e.payload;
    receiveFile.textContent = `✅ 完成! 共 ${data.totalFiles} 个文件`;
    receiveProgressFill.style.width = '100%';
    receivePercent.textContent = '100%';
    setTimeout(() => { receiveBar.style.display = 'none'; }, 5000);
  });

  await listen('receive-error', (e) => {
    const data = e.payload;
    receiveFile.textContent = `❌ 接收失败: ${data.message}`;
    setTimeout(() => { receiveBar.style.display = 'none'; }, 5000);
  });

  // ── macOS context menu integration ──
  await listen('pending-files', async (e) => {
    const { paths } = e.payload || {};
    if (!paths || paths.length === 0) return;

    if (sendCompleted) resetFilesForRetry();
    const existingPaths = new Set(files.map(f => f.path));

    for (const filePath of paths) {
      if (existingPaths.has(filePath)) continue;
      const fileResult = await api.validateDragFile(filePath);
      if (fileResult) {
        files.push({ ...fileResult, progress: 0, status: '等待' });
        existingPaths.add(fileResult.path);
        continue;
      }
      const name = filePath.split('/').pop();
      const folderResult = await api.validateDragFolder(filePath, name);
      if (folderResult) {
        files.push({ ...folderResult, progress: 0, status: '等待' });
        existingPaths.add(folderResult.path);
      }
    }

    if (files.length > 0) {
      dropZone.style.display = 'none';
      renderFileList();
      updateButtons();
    }
  });

  await listen('pending-strings', (e) => {
    const { texts } = e.payload || {};
    if (!texts || texts.length === 0) return;
    for (const text of texts) {
      showToast(`收到文本: ${text.substring(0, 80)}${text.length > 80 ? '...' : ''}`);
    }
  });
}

// Window control via Tauri
function setupWindowControls() {
  $('#btnMin')?.addEventListener('click', () => invoke('window_minimize'));
  $('#btnMax')?.addEventListener('click', () => invoke('window_maximize'));
  $('#btnClose')?.addEventListener('click', () => invoke('window_close'));
}

// ---- Init ----
async function init() {
  setupWindowControls();
  await setupEventListeners();

  // Pick up any pending items from macOS context menu (cold-start)
  try {
    const pending = await api.getPendingItems();
    if (pending && (pending.paths.length > 0 || pending.texts.length > 0)) {
      if (pending.paths.length > 0) {
        if (sendCompleted) resetFilesForRetry();
        const existingPaths = new Set(files.map(f => f.path));
        for (const filePath of pending.paths) {
          if (existingPaths.has(filePath)) continue;
          const fileResult = await api.validateDragFile(filePath);
          if (fileResult) {
            files.push({ ...fileResult, progress: 0, status: '等待' });
            existingPaths.add(fileResult.path);
            continue;
          }
          const name = filePath.split('/').pop();
          const folderResult = await api.validateDragFolder(filePath, name);
          if (folderResult) {
            files.push({ ...folderResult, progress: 0, status: '等待' });
            existingPaths.add(folderResult.path);
          }
        }
      }
      if (pending.texts.length > 0) {
        for (const text of pending.texts) {
          showToast(`收到文本: ${text.substring(0, 80)}${text.length > 80 ? '...' : ''}`);
        }
      }
      if (files.length > 0) {
        dropZone.style.display = 'none';
        renderFileList();
        updateButtons();
      }
    }
  } catch (_) {}

  const info = await api.getLocalInfo();
  localInfo.textContent = `本机: ${info.name} (${info.ip})`;
  localPort.textContent = info.port;

  // Change port button
  if (btnChangePort) {
    btnChangePort.addEventListener('click', async () => {
      btnChangePort.style.background = '#667eea';
      btnChangePort.style.color = 'white';
      setTimeout(() => {
        btnChangePort.style.background = 'transparent';
        btnChangePort.style.color = 'var(--text-dim)';
      }, 200);

      const dialog = createDialog(
        '更改监听端口',
        '请输入新的监听端口 (1024-65535)：',
        'number',
        localPort.textContent,
        '1024', '65535'
      );

      const confirmBtn = dialog.querySelector('#confirmBtn');
      const portInput = dialog.querySelector('#portInput');

      confirmBtn?.addEventListener('click', async () => {
        const portNum = parseInt(portInput.value);
        if (isNaN(portNum) || portNum < 1024 || portNum > 65535) {
          alert('请输入有效的端口号 (1024-65535)');
          return;
        }
        try {
          const result = await api.changePort(portNum);
          if (result.success) {
            localPort.textContent = result.port;
            dialog.remove();
            alert(`端口已更改为 ${result.port}`);
          }
        } catch (error) {
          alert(`更改端口失败: ${error}`);
        }
      });
    });
  }

  await loadTargets();

  // Target select change
  targetSelect.addEventListener('change', async () => {
    updateProtocolTags();
    if (targetSelect.value === 'manual:') {
      const result = await showManualInputDialog();
      if (result) {
        const tempValue = `lan:${result.ip}:${result.port}`;
        const existing = Array.from(targetSelect.options).find(opt => opt.value === tempValue);
        if (!existing) {
          const opt = document.createElement('option');
          opt.value = tempValue;
          opt.textContent = `📡 ${result.ip}:${result.port}`;
          const manualOpt = Array.from(targetSelect.options).find(o => o.value === 'manual:');
          if (manualOpt) targetSelect.insertBefore(opt, manualOpt.nextSibling);
          else targetSelect.appendChild(opt);
        }
        targetSelect.value = tempValue;
      } else {
        const firstValid = Array.from(targetSelect.options).find(o => o.value && o.value !== 'manual:');
        if (firstValid) targetSelect.value = firstValid.value;
      }
      updateProtocolTags();
    }
  });

  btnDestManager?.addEventListener('click', () => api.openDestManager());
  btnScanLan?.addEventListener('click', scanLanDevices);
  btnAddFile?.addEventListener('click', addFiles);
  btnAddFolder?.addEventListener('click', addFolder);
  btnRemove?.addEventListener('click', removeSelected);
  btnCancel?.addEventListener('click', cancelTransfer);
  btnSend?.addEventListener('click', sendFiles);
  btnClearAll?.addEventListener('click', clearAllFiles);

  setupDragDrop();

  // Periodic destination refresh
  setInterval(async () => {
    const newDests = await api.getDestinations();
    if (JSON.stringify(newDests) !== JSON.stringify(destinations)) {
      destinations = newDests;
      buildTargetList(destinations);
    }
  }, 3000);
}

// ---- Dialog helper ----
function createDialog(title, desc, inputType, defaultValue, min, max) {
  const dialog = document.createElement('div');
  dialog.style.cssText = 'position:fixed;top:0;left:0;width:100%;height:100%;background:rgba(0,0,0,0.6);display:flex;align-items:center;justify-content:center;z-index:1000;';
  dialog.innerHTML = `
    <div style="background:var(--bg-secondary);padding:24px;border-radius:10px;min-width:360px;box-shadow:0 8px 32px rgba(0,0,0,0.4);border:1px solid var(--border);">
      <h3 style="margin-top:0;margin-bottom:8px;color:var(--text-primary);font-size:16px;font-weight:600;">${title}</h3>
      <p style="color:var(--text-secondary);margin-bottom:20px;font-size:13px;">${desc}</p>
      <input type="${inputType}" id="portInput" value="${defaultValue}" min="${min}" max="${max}"
             style="width:100%;padding:10px 12px;border:1px solid var(--border);border-radius:6px;background:var(--bg-primary);color:var(--text-primary);font-size:14px;box-sizing:border-box;outline:none;margin-bottom:20px;">
      <div style="display:flex;justify-content:flex-end;gap:10px;">
        <button id="cancelBtn" style="padding:8px 20px;border:1px solid var(--border);background:var(--bg-hover);color:var(--text-secondary);border-radius:6px;cursor:pointer;font-size:13px;">取消</button>
        <button id="confirmBtn" style="padding:8px 20px;border:none;background:#60cdff;color:#191919;border-radius:6px;cursor:pointer;font-weight:600;font-size:13px;">确定</button>
      </div>
    </div>`;
  document.body.appendChild(dialog);

  const input = dialog.querySelector('input');
  input.focus();
  input.select();
  input.addEventListener('keydown', (e) => { if (e.key === 'Enter') dialog.querySelector('#confirmBtn').click(); });
  dialog.querySelector('#cancelBtn').addEventListener('click', () => dialog.remove());
  dialog.addEventListener('click', (e) => { if (e.target === dialog) dialog.remove(); });
  const escHandler = (e) => { if (e.key === 'Escape') { dialog.remove(); document.removeEventListener('keydown', escHandler); } };
  document.addEventListener('keydown', escHandler);

  return dialog;
}

// ---- Target list ----
async function loadTargets() {
  destinations = await api.getDestinations();
  buildTargetList(destinations);
}

function buildTargetList(savedDests, discoveredDevices) {
  const previousValue = targetSelect.value;
  targetSelect.innerHTML = '';
  let defaultId = null;

  if (savedDests && savedDests.length > 0) {
    const groupSaved = document.createElement('optgroup');
    groupSaved.label = '📡 已保存的目标';
    for (const d of savedDests) {
      const opt = document.createElement('option');
      opt.value = `dest:${d.id}`;
      opt.textContent = `${typeIcons[d.type] || '❓'} ${d.name}`;
      opt.dataset.dest = JSON.stringify(d);
      groupSaved.appendChild(opt);
      if (d.is_default) defaultId = d.id;
    }
    targetSelect.appendChild(groupSaved);
  }

  const groupLan = document.createElement('optgroup');
  groupLan.label = '🌐 局域网设备';
  const optManual = document.createElement('option');
  optManual.value = 'manual:';
  optManual.textContent = '✏️ 手动输入 IP...';
  groupLan.appendChild(optManual);

  if (discoveredDevices) {
    for (const dev of discoveredDevices) {
      if (dev.id === 'manual') continue;
      const opt = document.createElement('option');
      opt.value = `lan:${dev.ip}:${dev.port || 34567}`;
      opt.textContent = `💻 ${dev.name}`;
      opt.dataset.port = dev.port || 34567;
      groupLan.appendChild(opt);
    }
  }
  targetSelect.appendChild(groupLan);

  if (defaultId) {
    const isPreviousValid = Array.from(targetSelect.options).some(opt => opt.value === previousValue);
    if (!isPreviousValid || !previousValue) {
      targetSelect.value = `dest:${defaultId}`;
    }
  }
  updateProtocolTags();
}

function updateProtocolTags() {
  [tagLocal, tagFtp, tagSftp, tagWebdav, tagSmb].forEach(t => t.style.display = 'none');
  const val = targetSelect.value;
  if (!val) return;
  if (val.startsWith('dest:')) {
    const id = val.replace('dest:', '');
    const d = destinations.find(x => x.id === id);
    if (d) {
      switch (d.type) {
        case 'local': tagLocal.style.display = 'inline'; break;
        case 'ftp': tagFtp.style.display = 'inline'; break;
        case 'sftp': tagSftp.style.display = 'inline'; break;
        case 'webdav': tagWebdav.style.display = 'inline'; break;
        case 'smb': tagSmb.style.display = 'inline'; break;
      }
    }
  } else if (val.startsWith('lan:') || val.startsWith('manual:')) {
    tagLocal.style.display = 'inline';
  }
}

// ---- File operations ----
async function addFiles() {
  const selected = await api.selectFiles();
  if (selected.length > 0) {
    if (sendCompleted) { files.forEach(f => { f.progress = 0; f.status = '等待'; }); sendCompleted = false; }
    const existingPaths = new Set(files.map(f => f.path));
    const newFiles = selected.filter(f => !existingPaths.has(f.path));
    if (newFiles.length === 0) { alert('所选文件已在列表中'); return; }
    files.push(...newFiles.map(f => ({ ...f, progress: 0, status: '等待' })));
    dropZone.style.display = 'none';
    renderFileList();
    updateButtons();
  }
}

async function addFolder() {
  const selected = await api.selectFolder();
  if (selected.length > 0) {
    if (sendCompleted) { files.forEach(f => { f.progress = 0; f.status = '等待'; }); sendCompleted = false; }
    const existingPaths = new Set(files.map(f => f.path));
    const newFolders = selected.filter(f => !existingPaths.has(f.path));
    if (newFolders.length === 0) { alert('该文件夹已在列表中'); return; }
    files.push(...newFolders.map(f => ({ ...f, progress: 0, status: '等待' })));
    dropZone.style.display = 'none';
    renderFileList();
    updateButtons();
  }
}

function removeSelected() {
  if (selectedIndex >= 0 && selectedIndex < files.length) {
    files.splice(selectedIndex, 1);
    selectedIndex = -1;
    if (files.length === 0) dropZone.style.display = 'flex';
    renderFileList();
    updateButtons();
  } else {
    alert('请先点击选中要移除的文件');
  }
}

function cancelTransfer() { api.cancelSend(); isSending = false; updateButtons(); }

function clearAllFiles() {
  if (isSending) { alert('正在发送中，无法清空'); return; }
  files = [];
  selectedIndex = -1;
  dropZone.style.display = 'flex';
  renderFileList();
  updateButtons();
}

// ---- Render file list ----
function renderFileList() {
  fileList.querySelectorAll('.file-item').forEach(el => el.remove());
  if (files.length === 0) { dropZone.style.display = 'flex'; return; }

  for (let i = 0; i < files.length; i++) {
    const f = files[i];
    const row = document.createElement('div');
    row.className = 'file-item' + (i === selectedIndex ? ' selected' : '');
    row.dataset.index = i;

    row.innerHTML = `
      <div class="file-item-name" title="${escapeHtml(f.path)}">${f.isFolder ? '📁 ' + f.name : f.name}</div>
      <div class="file-item-size">${formatSize(f.size)}</div>
      <div class="file-item-progress"><div class="mini-progress"><div class="mini-progress-fill" style="width:${f.progress}%"></div></div></div>
      <div class="file-item-status ${getStatusClass(f.status)}">${f.status}</div>
    `;

    row.onclick = function() {
      selectedIndex = parseInt(this.dataset.index);
      renderFileList();
      updateButtons();
    };
    fileList.appendChild(row);
  }
}

function getStatusClass(status) {
  if (status.startsWith('发送中') || status.startsWith('📤')) return 'status-sending';
  if (status.startsWith('完成') || status.startsWith('✅')) return 'status-done';
  if (status.startsWith('错误') || status.startsWith('❌')) return 'status-error';
  return '';
}

function updateButtons() {
  btnSend.disabled = files.length === 0 || isSending;
  btnRemove.disabled = selectedIndex < 0 || isSending || files.length === 0;
  btnClearAll.disabled = isSending || files.length === 0;
  btnAddFile.disabled = isSending;
  btnAddFolder.disabled = isSending;
  btnCancel.disabled = !isSending;
}

// ---- Drag-drop (Tauri native onDragDropEvent) ----
function setupDragDrop() {
  const { getCurrentWebview } = window.__TAURI__?.webview || {};
  if (!getCurrentWebview) {
    console.warn('[DragDrop] webview module not available');
    return;
  }

  getCurrentWebview().onDragDropEvent(async (event) => {
    const { type, paths } = event.payload;

    if (type === 'over') {
      dropZone.classList.add('active');
      return;
    }
    if (type === 'leave') {
      dropZone.classList.remove('active');
      return;
    }
    if (type !== 'drop' || !paths || paths.length === 0) return;

    dropZone.classList.remove('active');

    const newFiles = [];
    for (const filePath of paths) {
      const fileResult = await api.validateDragFile(filePath);
      if (fileResult) {
        newFiles.push({ ...fileResult, progress: 0, status: '等待' });
        continue;
      }

      const name = filePath.split('/').pop() || filePath.split('\\').pop() || filePath;
      const folderResult = await api.validateDragFolder(filePath, name);
      if (folderResult) {
        newFiles.push({
          path: folderResult.path,
          name: folderResult.name + '/',
          size: folderResult.totalSize,
          isFolder: true,
          fileCount: folderResult.fileCount,
          progress: 0,
          status: '等待',
        });
      }
    }

    if (newFiles.length > 0) {
      const existingPaths = new Set(files.map(f => f.path));
      const uniqueNewFiles = newFiles.filter(f => !existingPaths.has(f.path));
      if (uniqueNewFiles.length === 0) return;
      if (sendCompleted) { files.forEach(f => { f.progress = 0; f.status = '等待'; }); sendCompleted = false; }
      files.push(...uniqueNewFiles);
      dropZone.style.display = 'none';
      renderFileList();
      updateButtons();
    }
  });
}

// ---- Manual IP dialog ----
async function showManualInputDialog() {
  return new Promise((resolve) => {
    const dialog = document.createElement('div');
    dialog.style.cssText = 'position:fixed;top:0;left:0;width:100%;height:100%;background:rgba(0,0,0,0.6);display:flex;align-items:center;justify-content:center;z-index:1000;';
    dialog.innerHTML = `
      <div style="background:var(--bg-secondary);padding:24px;border-radius:10px;min-width:360px;box-shadow:0 8px 32px rgba(0,0,0,0.4);border:1px solid var(--border);">
        <h3 style="margin-top:0;margin-bottom:8px;color:var(--text-primary);font-size:16px;font-weight:600;">手动输入目标地址</h3>
        <p style="color:var(--text-secondary);margin-bottom:20px;font-size:13px;">请输入目标设备的 IP 地址和端口：</p>
        <div style="margin-bottom:16px;">
          <label style="display:block;margin-bottom:6px;color:var(--text-secondary);font-size:13px;">IP 地址</label>
          <input type="text" id="ipInput" placeholder="例如: 192.168.1.100"
                 style="width:100%;padding:10px 12px;border:1px solid var(--border);border-radius:6px;background:var(--bg-primary);color:var(--text-primary);font-size:14px;box-sizing:border-box;outline:none;">
        </div>
        <div style="margin-bottom:20px;">
          <label style="display:block;margin-bottom:6px;color:var(--text-secondary);font-size:13px;">端口</label>
          <input type="number" id="portInput" value="34567" min="1024" max="65535"
                 style="width:100%;padding:10px 12px;border:1px solid var(--border);border-radius:6px;background:var(--bg-primary);color:var(--text-primary);font-size:14px;box-sizing:border-box;outline:none;">
        </div>
        <div style="display:flex;justify-content:flex-end;gap:10px;">
          <button id="cancelManualBtn" style="padding:8px 20px;border:1px solid var(--border);background:var(--bg-hover);color:var(--text-secondary);border-radius:6px;cursor:pointer;font-size:13px;">取消</button>
          <button id="confirmManualBtn" style="padding:8px 20px;border:none;background:#60cdff;color:#191919;border-radius:6px;cursor:pointer;font-weight:600;font-size:13px;">确定</button>
        </div>
      </div>`;
    document.body.appendChild(dialog);

    const ipInput = dialog.querySelector('#ipInput');
    const portInput = dialog.querySelector('#portInput');
    const confirmBtn = dialog.querySelector('#confirmManualBtn');

    ipInput.focus();
    const submitOnEnter = (e) => { if (e.key === 'Enter') { e.preventDefault(); confirmBtn.click(); } };
    ipInput.addEventListener('keydown', submitOnEnter);
    portInput.addEventListener('keydown', submitOnEnter);

    dialog.querySelector('#cancelManualBtn').addEventListener('click', () => { dialog.remove(); resolve(null); });
    confirmBtn.addEventListener('click', () => {
      const ip = ipInput.value.trim();
      const port = parseInt(portInput.value);
      if (!ip) { alert('请输入IP地址'); return; }
      if (!/^\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}$/.test(ip)) { alert('请输入有效的IP地址'); return; }
      if (isNaN(port) || port < 1024 || port > 65535) { alert('请输入有效的端口号 (1024-65535)'); return; }
      dialog.remove();
      resolve({ ip, port });
    });
    dialog.addEventListener('click', (e) => { if (e.target === dialog) { dialog.remove(); resolve(null); } });
    const escHandler = (e) => { if (e.key === 'Escape') { dialog.remove(); document.removeEventListener('keydown', escHandler); resolve(null); } };
    document.addEventListener('keydown', escHandler);
  });
}

// ---- Send ----
async function sendFiles() {
  const val = targetSelect.value;
  if (!val) { alert('请选择目标'); return; }

  let targetIp = null;
  let targetUrl = null;
  let d = null;

  if (val.startsWith('manual:')) {
    const result = await showManualInputDialog();
    if (!result) return;
    targetIp = result.ip;
    targetUrl = `local://${result.ip}:${result.port || 34567}`;
  }

  if (files.length === 0) { alert('请先添加文件'); return; }

  if (val.startsWith('dest:')) {
    const id = val.replace('dest:', '');
    d = destinations.find(x => x.id === id);
    if (!d) { alert('目标不存在'); return; }
    if (d.type === 'local') {
      targetIp = d.host;
    } else if (d.type === 'smb') {
      const user = d.user ? `${encodeURIComponent(d.user)}:${encodeURIComponent(d.pass || '')}@` : '';
      targetUrl = `smb://${user}${d.host}:${d.port}/${d.share || 'Shared'}${d.path || '/'}`;
    } else {
      const user = d.user ? `${encodeURIComponent(d.user)}:${encodeURIComponent(d.pass || '')}@` : '';
      targetUrl = `${d.type}://${user}${d.host}:${d.port}${d.path || '/'}`;
    }
  } else if (val.startsWith('lan:')) {
    const parts = val.replace('lan:', '').split(':');
    targetIp = parts[0];
    targetUrl = `local://${parts[0]}:${parseInt(parts[1]) || 34567}`;
  }

  isSending = true;
  sendCompleted = false;
  currentSendingIndex = -1;
  updateButtons();
  files.forEach(f => { f.progress = 0; f.status = '⏳ 等待'; });
  renderFileList();

  try {
    await api.sendFiles({
      targetIp,
      targetUrl,
      files: files.map(f => ({ path: f.path, name: f.name, size: f.size, isFolder: f.isFolder || false })),
      smbDomain: (d && d.type === 'smb') ? d.domain : undefined,
    });
  } catch (err) {
    // send-error event may have already handled this; apply fallback for any file still pending
    if (isSending) {
      const errMsg = '❌ ' + (err.message || String(err));
      for (const f of files) {
        if (f.status.startsWith('⏳') || f.status.startsWith('🔗')) {
          f.status = errMsg;
        }
      }
    }
    renderFileList();
    isSending = false;
    updateButtons();
  }
}

// ---- Scan LAN ----
async function scanLanDevices() {
  if (btnScanLan) {
    btnScanLan.disabled = true;
    btnScanLan.style.opacity = '0.5';
  }
  try {
    const devices = await api.scanLanDevices();
    if (devices && devices.length > 0) {
      buildTargetList(destinations, devices);
      alert(`发现 ${devices.length} 个设备！`);
    } else {
      alert('未发现其他设备，请确保其他设备正在运行文件传输应用。');
    }
  } catch (err) {
    console.error('扫描失败:', err);
    alert('扫描失败: ' + (err.message || err));
  } finally {
    if (btnScanLan) {
      btnScanLan.disabled = false;
      btnScanLan.style.opacity = '1';
    }
  }
}

// ---- Helpers ----
function formatSize(bytes) {
  if (bytes === 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.floor(Math.log(bytes) / Math.log(1024));
  return (bytes / Math.pow(1024, i)).toFixed(i > 0 ? 1 : 0) + ' ' + units[i];
}

function escapeHtml(str) {
  return str.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

function showToast(message, isError = false) {
  const toast = document.createElement('div');
  toast.style.cssText = `
    position:fixed;bottom:60px;left:50%;transform:translateX(-50%) translateY(10px);
    padding:10px 20px;border-radius:8px;font-size:13px;color:#fff;
    background:${isError ? '#f44336' : '#10b981'};
    box-shadow:0 4px 16px rgba(0,0,0,0.3);opacity:0;transition:opacity 0.25s, transform 0.25s;
    z-index:2000;pointer-events:none;
  `;
  toast.textContent = message;
  document.body.appendChild(toast);
  requestAnimationFrame(() => { toast.style.opacity = '1'; toast.style.transform = 'translateX(-50%) translateY(0)'; });
  setTimeout(() => { toast.style.opacity = '0'; toast.style.transform = 'translateX(-50%) translateY(10px)'; setTimeout(() => toast.remove(), 300); }, 2000);
}

init().catch(err => {
  console.error('[Renderer] init error:', err);
});
