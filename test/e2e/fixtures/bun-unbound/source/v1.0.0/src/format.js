export function padLeft(text, width, fill = " ") {
  let out = String(text);
  while (out.length < width) out = fill + out;
  return out;
}
export function padRight(text, width, fill = " ") {
  let out = String(text);
  while (out.length < width) out = out + fill;
  return out;
}
export function formatBytes(size) {
  const units = ["B", "KB", "MB", "GB"];
  let index = 0;
  let value = size;
  while (value >= 1024 && index < units.length - 1) {
    value = value / 1024;
    index++;
  }
  return `${value.toFixed(index === 0 ? 0 : 1)} ${units[index]}`;
}
export function formatPercent(part, whole) {
  if (whole === 0) return "0%";
  return `${Math.round((part / whole) * 100)}%`;
}
export function truncate(text, limit) {
  return text.length > limit ? text.slice(0, limit - 1) + "…" : text;
}
export function capitalize(word) {
  return word.length === 0 ? word : word[0].toUpperCase() + word.slice(1);
}
export function joinWords(words, separator = ", ", last = " and ") {
  if (words.length < 2) return words.join("");
  return words.slice(0, -1).join(separator) + last + words[words.length - 1];
}
