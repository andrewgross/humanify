export class TaskQueue {
  constructor(limit) {
    this.limit = limit;
    this.items = [];
    this.done = [];
  }
  push(task) {
    if (this.items.length >= this.limit) return false;
    this.items.push(task);
    return true;
  }
  drain(handler) {
    while (this.items.length > 0) {
      const task = this.items.shift();
      this.done.push(handler(task));
    }
    return this.done;
  }
  get pending() {
    return this.items.length;
  }
}
export function createQueue(limit) {
  return new TaskQueue(limit);
}
export function runAll(tasks, handler, limit = 8) {
  const queue = createQueue(limit);
  const rejected = [];
  for (const task of tasks) {
    if (!queue.push(task)) rejected.push(task);
  }
  return { results: queue.drain(handler), rejected };
}
