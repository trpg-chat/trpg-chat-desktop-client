const bar = document.querySelector('.titlebar');
const appWindow = window.__TAURI__.window.getCurrentWindow();

bar.innerHTML = `
  <button type="button" class="menu-trigger brand" data-menu="campfire" aria-haspopup="menu">营火<span class="chevron" aria-hidden="true"></span></button>
  <button type="button" class="menu-trigger" data-menu="edit" aria-haspopup="menu">编辑</button>
  <span class="window-caption"></span>
  <button type="button" class="window-control" data-action="minimize" title="最小化" aria-label="最小化"><i aria-hidden="true"></i></button>
  <button type="button" class="window-control" data-action="maximize" title="最大化" aria-label="最大化"><i aria-hidden="true"></i></button>
  <button type="button" class="window-control" data-action="close" title="关闭" aria-label="关闭"><i aria-hidden="true"></i></button>
`;

const caption = bar.querySelector('.window-caption');
caption.textContent = bar.dataset.caption;
if (bar.hasAttribute('data-chat')) {
  void window.__TAURI__.webview
    .getCurrentWebview()
    .listen('chat-caption', ({ payload }) => {
      caption.textContent = payload;
      caption.title = payload;
    });
}
const maximize = bar.querySelector('[data-action="maximize"]');

async function updateMaximizeButton() {
  const maximized = await appWindow.isMaximized();
  maximize.classList.toggle('restores', maximized);
  maximize.title = maximized ? '还原' : '最大化';
  maximize.setAttribute('aria-label', maximize.title);
}

// Keep the text field or chat selection active when opening an editing menu.
bar.addEventListener('mousedown', (event) => {
  if (event.button !== 0) return;
  event.preventDefault();
  if (event.target.closest('button')) return;
  if (event.detail === 2) void appWindow.toggleMaximize();
  else void appWindow.startDragging();
});

function openMenu(trigger) {
  const { left, bottom } = trigger.getBoundingClientRect();
  return window.__TAURI__.core.invoke('open_menu', {
    id: trigger.dataset.menu,
    x: left,
    y: bottom,
  });
}

bar.addEventListener('keydown', (event) => {
  if (event.key === 'ArrowDown' && event.target.matches('[data-menu]')) {
    event.preventDefault();
    void openMenu(event.target);
  }
});

bar.addEventListener('click', (event) => {
  const trigger = event.target.closest('button');
  if (!trigger) return;
  if (trigger.dataset.menu) void openMenu(trigger);
  else if (trigger.dataset.action === 'minimize') void appWindow.minimize();
  else if (trigger.dataset.action === 'maximize')
    void appWindow.toggleMaximize();
  else if (trigger.dataset.action === 'close') void appWindow.close();
});

void appWindow.onResized(updateMaximizeButton);
void updateMaximizeButton();
