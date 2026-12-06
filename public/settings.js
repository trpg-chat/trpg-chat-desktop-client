const form = document.querySelector('form');
const address = document.querySelector('#address');
const button = form.querySelector('button[type="submit"]');
const error = document.querySelector('.error');
const invoke = window.__TAURI__.core.invoke;

function showError(message) {
  error.textContent = message;
  error.hidden = false;
}

async function connect(remember) {
  button.disabled = true;
  address.readOnly = true;
  button.textContent = '正在连接…';
  error.hidden = true;
  try {
    await invoke('connect', { address: address.value.trim(), remember });
  } catch (problem) {
    showError(typeof problem === 'string' ? problem : '连接失败，请重试。');
    if (remember) address.focus();
  } finally {
    button.disabled = false;
    address.readOnly = false;
    button.textContent = '连接服务器';
  }
}

form.addEventListener('submit', (event) => {
  event.preventDefault();
  if (!button.disabled) void connect(true);
});

async function loadSettings() {
  button.disabled = true;
  try {
    address.value = await invoke('server_settings');
    await connect(false);
  } catch {
    showError('读取服务器设置失败，请重新输入地址。');
  } finally {
    button.disabled = false;
  }
}

void loadSettings();
