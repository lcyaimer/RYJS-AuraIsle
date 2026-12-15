export function loadJSON(key, fallback) {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return fallback;
    return JSON.parse(raw);
  } catch {
    return fallback;
  }
}

export function saveJSON(key, value) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch (error) {
    console.warn(`[aura] unable to persist ${key}`, error);
  }
}

export function removeKey(key) {
  try {
    localStorage.removeItem(key);
  } catch {
    /* noop */
  }
}

export function loadSet(key) {
  const values = loadJSON(key, []);
  return new Set(Array.isArray(values) ? values.map(String) : []);
}

export function saveSet(key, set, limit = 300) {
  const values = Array.from(set);
  const trimmed = values.length > limit ? values.slice(values.length - limit) : values;
  saveJSON(key, trimmed);
}
