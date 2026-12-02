export function ripple(node) {
  function spawn(event) {
    if (event.button !== 0) return;
    const rect = node.getBoundingClientRect();
    const size = Math.hypot(rect.width, rect.height) * 2;
    const x = event.clientX - rect.left;
    const y = event.clientY - rect.top;
    const el = document.createElement('span');
    el.className = 'ripple';
    el.style.left = `${x}px`;
    el.style.top = `${y}px`;
    el.style.width = `${size}px`;
    el.style.height = `${size}px`;
    el.style.marginLeft = `${-size / 2}px`;
    el.style.marginTop = `${-size / 2}px`;
    el.addEventListener('animationend', () => el.remove());
    node.append(el);
  }

  node.addEventListener('pointerdown', spawn);

  return {
    destroy() {
      node.removeEventListener('pointerdown', spawn);
    },
  };
}
