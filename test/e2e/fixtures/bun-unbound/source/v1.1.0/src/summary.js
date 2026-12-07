export function describeEntries(entries, label) {
  const rows = entries.map((entry) => `${label}: ${entry.name} (${entry.size} bytes)`);
  return rows.join("\n");
}

export function totalSize(entries) {
  let total = 0;
  for (const entry of entries) total += entry.size;
  return total;
}

export function largest(entries) {
  let best = entries[0];
  for (const entry of entries) if (entry.size > best.size) best = entry;
  return best;
}


export function groupEntries(entries, isActive) {
  if (!FEATURE_GROUPING) return entries.map((entry) => ({ type: "single", entry }));
  let pending = null;
  const groups = [];
  function flush(active) {
    if (pending && pending.count > 0) {
      groups.push({ type: "group", count: pending.count, active });
    }
    pending = null;
  }
  for (const entry of entries) {
    if (entry.size < 20) {
      pending = pending || { count: 0 };
      pending.count++;
    } else {
      flush(false);
      groups.push({ type: "single", entry });
    }
  }
  flush(isActive);
  return groups;
}
