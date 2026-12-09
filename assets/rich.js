'use strict';

const EXPRESSION_LIMIT = 256;

function calculate(query) {
  const input = query.trim();
  if (input.length > EXPRESSION_LIMIT || new TextEncoder().encode(input).length > EXPRESSION_LIMIT) {
    throw new Error('Expression is too long');
  }
  const normalized = input.replace(/\?+$/, '').split(/[ \t\n\r\f]+/).filter(Boolean).join(' ')
    .replace(/[A-Z]/g, (ch) => ch.toLowerCase()).replace(/[x×]/g, '*').replace(/÷/g, '/').replace(/−/g, '-')
    .replace(/^what is /, '');
  const separator = ' is what % of ';
  const index = normalized.indexOf(separator);
  if (index !== -1) {
    const part = arithmetic(normalized.slice(0, index));
    const whole = arithmetic(normalized.slice(index + separator.length));
    return { value: finite(divide(part, whole) * 100), suffix: '%' };
  }
  return { value: arithmetic(normalized), suffix: '' };
}

function finite(value) {
  if (!Number.isFinite(value)) throw new Error('Result is not finite');
  return value;
}

function divide(value, divisor) {
  if (divisor === 0) throw new Error('Cannot divide by zero');
  return value / divisor;
}

function arithmetic(input) {
  let pos = 0;
  const take = (token) => {
    while (input[pos] === ' ') pos++;
    if (!input.startsWith(token, pos)) return false;
    pos += token.length;
    return true;
  };
  function factor() {
    if (take('+')) return factor();
    if (take('-')) return -factor();
    let value;
    if (take('(')) {
      value = expression();
      if (!take(')')) throw new Error('Missing closing parenthesis');
    } else {
      const match = input.slice(pos).match(/^(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?/);
      if (!match) throw new Error('Enter a valid expression');
      pos += match[0].length;
      value = finite(Number(match[0]));
    }
    if (take('%')) {
      value /= 100;
      if (take('of ')) value = finite(value * factor());
    }
    return value;
  }
  function term() {
    let value = factor();
    for (;;) {
      if (take('*')) value = finite(value * factor());
      else if (take('/')) value = finite(divide(value, factor()));
      else return value;
    }
  }
  function expression() {
    let value = term();
    for (;;) {
      if (take('+')) value = finite(value + term());
      else if (take('-')) value = finite(value - term());
      else return value;
    }
  }
  const value = expression();
  if (pos !== input.length) throw new Error('Enter a valid expression');
  return value;
}

function normalizeHex(value) {
  if (!/^#[\da-f]{3}(?:[\da-f]{3})?$/i.test(value)) return null;
  const hex = value.toLowerCase();
  return hex.length === 4 ? `#${[...hex.slice(1)].map((digit) => digit.repeat(2)).join('')}` : hex;
}

function hexToHsv(hex, previousHue) {
  const [red, green, blue] = hex.slice(1).match(/../g).map((channel) => parseInt(channel, 16) / 255);
  const value = Math.max(red, green, blue);
  const chroma = value - Math.min(red, green, blue);
  if (chroma === 0) return [previousHue, 0, value];
  const sector = value === red ? (green - blue) / chroma
    : value === green ? 2 + (blue - red) / chroma : 4 + (red - green) / chroma;
  return [(sector * 60 + 360) % 360, chroma / value, value];
}

function hsvToHex(hue, saturation, value) {
  const chroma = value * saturation;
  const sector = hue / 60;
  const middle = chroma * (1 - Math.abs(sector % 2 - 1));
  const rgb = [[chroma, middle, 0], [middle, chroma, 0], [0, chroma, middle],
    [0, middle, chroma], [middle, 0, chroma], [chroma, 0, middle]][Math.floor(sector) % 6];
  return `#${rgb.map((channel) => Math.round((channel + value - chroma) * 255).toString(16).padStart(2, '0')).join('')}`;
}

if (typeof module !== 'undefined') module.exports = { calculate, normalizeHex, hexToHsv, hsvToHex };
if (typeof document !== 'undefined') {
  document.querySelectorAll('[data-rich-calculator]').forEach((card) => {
    const input = card.querySelector('[data-calc-expression]');
    const output = card.querySelector('.rich-value');
    const status = card.querySelector('[data-calc-status]');
    const run = (showError) => {
      status.textContent = '';
      try {
        const { value, suffix } = calculate(input.value);
        output.textContent = `${Number(value.toPrecision(12))}${suffix}`;
        return `${value}${suffix}`;
      } catch (error) {
        output.textContent = '';
        if (showError) status.textContent = error.message;
        return null;
      }
    };
    let resolved = run(false);
    input.addEventListener('input', () => { resolved = null; run(false); });
    input.addEventListener('keydown', (event) => {
      if (event.key === 'Enter') { event.preventDefault(); resolved = run(true); }
    });
    card.querySelectorAll('[data-calc-key]').forEach((button) => button.addEventListener('click', () => {
      const key = button.dataset.calcKey;
      if (key === '=') { resolved = run(true); return; }
      if (resolved !== null && key !== '⌫') {
        input.value = '+−×÷%'.includes(key) ? resolved : '';
        input.setSelectionRange(input.value.length, input.value.length);
      }
      resolved = null;
      const { selectionStart: start, selectionEnd: end } = input;
      if (key === 'C') input.value = '';
      else if (key === '⌫') input.setRangeText('', Math.max(0, start - (start === end ? 1 : 0)), end, 'end');
      else if (input.value.length - (end - start) < EXPRESSION_LIMIT) input.setRangeText(key, start, end, 'end');
      run(false);
    }));
  });

  document.querySelectorAll('[data-rich-conversion]').forEach((card) => {
    const amount = card.querySelector('[data-conversion-amount]');
    const from = card.querySelector('[data-conversion-from]');
    const to = card.querySelector('[data-conversion-to]');
    const difference = card.querySelector('[data-conversion-difference]');
    const output = card.querySelector('.rich-value');
    const status = card.querySelector('[data-conversion-status]');
    const update = () => {
      const source = from.selectedOptions[0].dataset;
      const target = to.selectedOptions[0].dataset;
      const number = Number(amount.value);
      const result = (number + (difference.checked ? 0 : Number(source.offset))) * Number(source.scale) / Number(target.scale) - (difference.checked ? 0 : Number(target.offset));
      if (!amount.value || !Number.isFinite(result)) { status.textContent = 'Enter a finite amount'; return; }
      output.textContent = `${Number(result.toPrecision(12))} ${to.value}`;
      status.textContent = '';
    };
    [amount, from, to, difference].forEach((control) => control.addEventListener('input', update));
  });

  document.querySelectorAll('[data-rich-color]').forEach((card) => {
    const hex = card.querySelector('[data-color-hex]');
    const controls = card.querySelector('.rich-color-controls');
    const field = card.querySelector('[data-color-field]');
    const hueSlider = card.querySelector('[data-color-hue]');
    const preview = card.querySelector('[data-color-preview] rect');
    const status = card.querySelector('[data-color-status]');
    const clamp = (value) => Math.max(0, Math.min(1, value));
    let [hue, saturation, value] = hexToHsv(hex.value, 0);
    const draw = (color, syncHex = true) => {
      field.style.backgroundColor = `hsl(${hue} 100% 50%)`;
      field.style.setProperty('--color-x', `${saturation * 100}%`);
      field.style.setProperty('--color-y', `${(1 - value) * 100}%`);
      hueSlider.value = String(Math.round(hue) % 360);
      preview.setAttribute('fill', color);
      if (syncHex) hex.value = color;
      hex.removeAttribute('aria-invalid');
      status.textContent = '';
    };
    draw(hex.value);
    hex.readOnly = false;
    controls.hidden = false;
    hex.addEventListener('input', () => {
      const color = normalizeHex(hex.value);
      if (color === null) {
        hex.setAttribute('aria-invalid', 'true');
        status.textContent = 'Enter a hex color such as #abc or #aabbcc.';
        return;
      }
      [hue, saturation, value] = hexToHsv(color, hue);
      draw(color, false);
    });
    hueSlider.addEventListener('input', () => {
      hue = Number(hueSlider.value);
      draw(hsvToHex(hue, saturation, value));
    });
    const pick = (event) => {
      const bounds = field.getBoundingClientRect();
      saturation = clamp((event.clientX - bounds.left) / bounds.width);
      value = clamp(1 - (event.clientY - bounds.top) / bounds.height);
      draw(hsvToHex(hue, saturation, value));
    };
    field.addEventListener('pointerdown', (event) => {
      if (!event.isPrimary || event.button !== 0) return;
      field.focus({ preventScroll: true });
      field.setPointerCapture(event.pointerId);
      pick(event);
    });
    field.addEventListener('pointermove', (event) => {
      if (field.hasPointerCapture(event.pointerId)) pick(event);
    });
    field.addEventListener('keydown', (event) => {
      const step = event.shiftKey ? 0.1 : 0.01;
      switch (event.key) {
        case 'ArrowLeft': saturation = clamp(saturation - step); break;
        case 'ArrowRight': saturation = clamp(saturation + step); break;
        case 'ArrowUp': value = clamp(value + step); break;
        case 'ArrowDown': value = clamp(value - step); break;
        default: return;
      }
      event.preventDefault();
      const color = hsvToHex(hue, saturation, value);
      draw(color);
      status.textContent = color;
    });
  });

  document.querySelectorAll('[data-rich-timer]').forEach((card) => {
    const duration = card.querySelector('[data-timer-duration]');
    const value = card.querySelector('.rich-value');
    const status = card.querySelector('[data-timer-status]');
    const seconds = Number(card.dataset.richTimer);
    const stopwatch = duration === null;
    const title = stopwatch ? 'Stopwatch' : 'Timer';
    let offset = seconds * 1000;
    let started = 0;
    let interval = null;
    const stop = () => {
      clearInterval(interval);
      interval = null;
      if (duration) duration.disabled = false;
    };
    const current = () => {
      if (interval === null) return offset;
      const elapsed = performance.now() - started;
      return stopwatch ? offset + elapsed : Math.max(0, offset - elapsed);
    };
    const update = () => {
      const milliseconds = current();
      const seconds = stopwatch ? Math.floor(milliseconds / 1000) : Math.ceil(milliseconds / 1000);
      value.textContent = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60].map((part) => String(part).padStart(2, '0')).join(':');
      if (!stopwatch && milliseconds === 0 && interval !== null) {
        offset = 0;
        stop();
        status.textContent = 'Timer finished';
      }
    };
    const validDuration = () => {
      if (!duration || (duration.value && duration.validity.valid)) return true;
      status.textContent = 'Enter 1 to 604800 seconds';
      return false;
    };
    const reset = () => {
      if (!validDuration()) return false;
      offset = duration ? Number(duration.value) * 1000 : 0;
      update();
      return true;
    };
    duration?.addEventListener('input', () => {
      if (interval === null && reset()) status.textContent = '';
    });
    card.querySelector('[data-timer-start]').addEventListener('click', () => {
      if (interval !== null || !validDuration()) return;
      if (duration) {
        if (offset === 0) reset();
        duration.disabled = true;
      }
      status.textContent = `${title} running`;
      started = performance.now();
      interval = setInterval(update, 200);
      update();
    });
    card.querySelector('[data-timer-pause]').addEventListener('click', () => {
      if (interval === null) return;
      update();
      if (interval !== null) {
        offset = current();
        stop();
        update();
        status.textContent = `${title} paused`;
      }
    });
    card.querySelector('[data-timer-reset]').addEventListener('click', () => {
      stop();
      if (reset()) status.textContent = `${title} reset`;
    });
  });
}
