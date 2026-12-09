document.querySelectorAll('.weather-card').forEach((card) => {
  const detail = card.querySelector('.weather-detail');
  const points = card.querySelectorAll('.weather-point');
  let activePoint;
  const showPoint = (point) => {
    activePoint?.classList.remove('is-active');
    activePoint = point;
    point.classList.add('is-active');
    detail.textContent = point.getAttribute('aria-label');
  };
  points.forEach((point) => {
    point.addEventListener('pointerenter', () => showPoint(point));
    point.addEventListener('focus', () => showPoint(point));
    point.addEventListener('click', () => showPoint(point));
    point.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        showPoint(point);
      }
    });
  });

  const controls = card.querySelector('.weather-units');
  const temperatures = card.querySelectorAll('[data-weather-alt]');
  controls.addEventListener('click', () => {
    temperatures.forEach((element) => {
      const alternate = element.getAttribute('data-weather-alt');
      element.setAttribute('data-weather-alt', element.textContent);
      element.textContent = alternate;
      if (element.localName === 'title') element.parentElement.setAttribute('aria-label', alternate);
    });
    controls.setAttribute('aria-checked', String(controls.getAttribute('aria-checked') !== 'true'));
    if (activePoint) detail.textContent = activePoint.getAttribute('aria-label');
  });
  controls.hidden = false;
});
