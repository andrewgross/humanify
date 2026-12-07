export function sum(values) {
  let total = 0;
  for (const value of values) total += value;
  return total;
}
export function mean(values) {
  return values.length === 0 ? 0 : sum(values) / values.length;
}
export function median(values) {
  const sorted = [...values].sort((left, right) => left - right);
  const middle = sorted.length >> 1;
  return sorted.length % 2 === 1 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}
export function variance(values) {
  const center = mean(values);
  return mean(values.map((value) => (value - center) ** 2));
}
export function range(values) {
  return Math.max(...values) - Math.min(...values);
}
export function histogram(values, bucketSize) {
  const buckets = new Map();
  for (const value of values) {
    const bucket = Math.floor(value / bucketSize) * bucketSize;
    buckets.set(bucket, (buckets.get(bucket) || 0) + 1);
  }
  return [...buckets.entries()].sort((left, right) => left[0] - right[0]);
}
