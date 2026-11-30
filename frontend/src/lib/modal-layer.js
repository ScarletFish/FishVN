const layers = new Set();

function sync() {
  const app = document.getElementById('app');
  if (!app) return;
  app.toggleAttribute('inert', layers.size > 0);
}

export function enterLayer() {
  const token = {};
  layers.add(token);
  sync();
  return () => {
    if (!layers.delete(token)) return;
    sync();
  };
}

export function layerCount() {
  return layers.size;
}
