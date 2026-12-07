export function extensionOf(name) {
  const dot = name.lastIndexOf(".");
  return dot <= 0 ? "" : name.slice(dot + 1);
}
export function stemOf(name) {
  const dot = name.lastIndexOf(".");
  return dot <= 0 ? name : name.slice(0, dot);
}
export function withExtension(name, extension) {
  return `${stemOf(name)}.${extension}`;
}
export function isHidden(name) {
  return name.startsWith(".");
}
export function groupByExtension(names) {
  const groups = {};
  for (const name of names) {
    const key = extensionOf(name) || "(none)";
    (groups[key] ||= []).push(name);
  }
  return groups;
}
export function commonPrefix(names) {
  if (names.length === 0) return "";
  let prefix = names[0];
  for (const name of names) {
    while (!name.startsWith(prefix)) prefix = prefix.slice(0, -1);
  }
  return prefix;
}
