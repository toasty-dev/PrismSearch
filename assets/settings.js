(() => {
  const nav = document.querySelector('.settings-nav');
  if (!nav) return;
  const markSection = () => {
    for (const link of nav.querySelectorAll('a')) {
      if (link.hash === (location.hash || '#providers')) link.setAttribute('aria-current', 'location');
      else link.removeAttribute('aria-current');
    }
  };
  window.addEventListener('hashchange', markSection);
  markSection();
})();

(() => {
  const fallback = document.querySelector('[data-provider-fallback]');
  const editor = document.querySelector('[data-provider-editor]');
  if (!fallback || !editor) return;
  const slots = [...fallback.querySelectorAll('select')];
  const names = new Map([...slots[0].options].filter(option => option.value)
    .map(option => [option.value, option.textContent]));
  const pool = document.querySelector('[data-provider-limit-pool]');
  const limits = new Map([...pool.children].map(label => [label.dataset.providerLimit, label]));
  const order = slots.map(slot => slot.value).filter(Boolean);
  const list = editor.querySelector('[data-provider-list]');
  const available = editor.querySelector('[data-provider-available]');
  const add = editor.querySelector('[data-provider-add]');
  const status = editor.querySelector('[data-provider-status]');
  const template = editor.querySelector('[data-provider-template]');
  let dragging;

  const render = () => {
    for (const [index, slot] of slots.entries()) slot.value = order[index] || '';
    for (const [id, label] of limits) {
      label.querySelector('input').disabled = !order.includes(id);
      pool.append(label);
    }
    list.replaceChildren(...order.map((id, index) => {
      const row = template.content.firstElementChild.cloneNode(true);
      row.dataset.providerId = id;
      row.querySelector('[data-provider-name]').textContent = names.get(id);
      row.insertBefore(limits.get(id), row.querySelector('.provider-actions'));
      for (const [action, label, disabled] of [
        ['up', 'Move up', index === 0],
        ['down', 'Move down', index === order.length - 1],
        ['remove', 'Remove', order.length === 1],
      ]) {
        const button = row.querySelector(`[data-provider-action="${action}"]`);
        button.disabled = disabled;
        button.setAttribute('aria-label', `${label} ${names.get(id)}`);
      }
      return row;
    }));
    const choices = [...names].filter(([id]) => !order.includes(id));
    available.replaceChildren(...choices.map(([id, name]) => new Option(name, id)));
    if (!choices.length) available.add(new Option('All providers enabled', ''));
    available.disabled = add.disabled = !choices.length;
  };
  const focusRow = (index, action) => {
    const row = list.children[index];
    const next = row?.querySelector(`[data-provider-action="${action}"]:not(:disabled)`)
      || row?.querySelector('button:not(:disabled)');
    (next || available).focus();
  };
  const move = (from, to) => {
    if (from < 0 || from === to || to < 0 || to >= order.length) return;
    const [id] = order.splice(from, 1);
    order.splice(to, 0, id);
    render();
    status.textContent = `${names.get(id)} moved to position ${to + 1}.`;
  };
  const clearDrop = () => list.querySelector('.provider-drop')?.classList.remove('provider-drop');
  add.addEventListener('click', () => {
    const id = available.value;
    if (!id || order.includes(id)) return;
    order.push(id);
    render();
    status.textContent = `${names.get(id)} added.`;
    if (available.disabled) focusRow(order.length - 1, 'up');
  });
  list.addEventListener('click', ({ target }) => {
    const button = target.closest('[data-provider-action]');
    if (!button || button.disabled) return;
    const id = button.closest('[data-provider-id]').dataset.providerId;
    const index = order.indexOf(id);
    const action = button.dataset.providerAction;
    if (action === 'remove') {
      order.splice(index, 1);
      render();
      status.textContent = `${names.get(id)} removed.`;
      focusRow(Math.min(index, order.length - 1), 'remove');
    } else {
      const to = index + (action === 'up' ? -1 : 1);
      move(index, to);
      focusRow(to, action);
    }
  });
  list.addEventListener('dragstart', (event) => {
    if (!event.target.matches('.provider-grip')) return;
    dragging = event.target.closest('[data-provider-id]').dataset.providerId;
    event.dataTransfer.setData('text/plain', 'provider');
    event.dataTransfer.effectAllowed = 'move';
  });
  list.addEventListener('dragover', (event) => {
    const row = event.target.closest('[data-provider-id]');
    if (!dragging || !row) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'move';
    clearDrop();
    row.classList.add('provider-drop');
  });
  list.addEventListener('drop', (event) => {
    const row = event.target.closest('[data-provider-id]');
    if (!dragging || !row) return;
    event.preventDefault();
    move(order.indexOf(dragging), order.indexOf(row.dataset.providerId));
    clearDrop();
    dragging = undefined;
  });
  list.addEventListener('dragend', () => {
    clearDrop();
    dragging = undefined;
  });
  render();
  fallback.hidden = true;
  pool.hidden = true;
  editor.hidden = false;
})();

(() => {
  const saved = document.querySelector('[name="theme"]');
  if (!saved) return;
  const editor = document.querySelector('.theme-editor');
  const palette = editor.querySelector('[data-theme-palette]');
  const preview = editor.querySelector('[data-theme-preview]');
  const keys = editor.querySelectorAll('[data-theme-key]');
  const colors = editor.querySelectorAll('[data-theme-color]');
  const defaults = () => JSON.parse(saved.dataset.themeDefault);
  const fonts = {
    system: 'system-ui, sans-serif',
    serif: 'ui-serif, Georgia, serif',
    mono: 'ui-monospace, Consolas, monospace',
  };
  let theme = saved.value ? JSON.parse(saved.value) : defaults();

  const activePalette = () => theme.mode === 'system'
    ? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')
    : theme.mode;
  const showPalette = () => {
    for (const color of colors) color.value = theme[palette.value][color.dataset.themeColor];
    for (const [key, value] of Object.entries(theme[palette.value])) {
      preview.style.setProperty(`--${key.replaceAll('_', '-')}`, value);
    }
    preview.style.setProperty('--font', fonts[theme.font]);
    preview.style.setProperty('--radius', `${theme.radius}px`);
    preview.style.setProperty('--preview-size', `${theme.text_size}px`);
    preview.style.setProperty('--preview-width', `${theme.width / 80 * 100}%`);
  };
  const load = () => {
    for (const field of keys) field.value = theme[field.dataset.themeKey];
    palette.value = activePalette();
    showPalette();
  };
  editor.addEventListener('input', ({ target }) => {
    if (target.dataset.themeKey) {
      if (!target.validity.valid) return;
      theme[target.dataset.themeKey] = target.type === 'number' ? target.valueAsNumber : target.value;
      if (target.dataset.themeKey === 'mode') palette.value = activePalette();
    } else if (target.dataset.themeColor) {
      theme[palette.value][target.dataset.themeColor] = target.value;
    }
    if (target !== palette) saved.value = JSON.stringify(theme);
    showPalette();
  });
  editor.addEventListener('invalid', ({ target }) => {
    const details = target.closest('details');
    if (details) details.open = true;
  }, true);
  editor.querySelector('[data-theme-reset]').addEventListener('click', () => {
    theme = defaults();
    saved.value = '';
    load();
  });
  load();
  editor.hidden = false;
})();
