import { isBuffer, moduleId, nodeBuffer } from "./node-util.js";
import { describeEntries, groupEntries, largest, totalSize } from "./summary.js";
import { capitalize, formatBytes, formatPercent, joinWords, padLeft, padRight, truncate } from "./format.js";
import { histogram, mean, median, range, variance } from "./stats.js";
import { commonPrefix, extensionOf, groupByExtension, isHidden, withExtension } from "./paths.js";
import { runAll } from "./queue.js";

const entries = [
  { name: "alpha.bin", size: 12 },
  { name: "beta.bin", size: 30 },
  { name: "alpine.txt", size: 2048 },
  { name: ".cache", size: 7 },
];

function sizeReport(sizes) {
  return {
    mean: mean(sizes),
    median: median(sizes),
    range: range(sizes),
    variance: Math.round(variance(sizes)),
    histogram: histogram(sizes, 1000),
  };
}

function nameReport(names) {
  return {
    prefix: commonPrefix(names.filter((name) => !isHidden(name))),
    extensions: Object.keys(groupByExtension(names)),
    renamed: names.map((name) => withExtension(name, "bak")),
    listed: joinWords(names.map((name) => capitalize(truncate(name, 8)))),
  };
}

function tableRows(rows) {
  const total = totalSize(rows);
  return rows.map(
    (row) =>
      `${padRight(row.name, 12)}${padLeft(formatBytes(row.size), 9)}${padLeft(formatPercent(row.size, total), 6)} ${extensionOf(row.name)}`,
  );
}

export function report() {
  const sizes = entries.map((entry) => entry.size);
  const names = entries.map((entry) => entry.name);
  return {
    text: describeEntries(entries, "file"),
    total: totalSize(entries),
    groups: groupEntries(entries, true).length,
    sizes: sizeReport(sizes),
    names: nameReport(names),
    table: tableRows(entries),
    queued: runAll(names, (name) => name.length, 3),
    buffer: isBuffer(Buffer.from("x")),
    hasNodeBuffer: nodeBuffer !== undefined,
    moduleId: moduleId || null,
    largest: largest(entries).name,
  };
}

console.log(JSON.stringify(report()));
