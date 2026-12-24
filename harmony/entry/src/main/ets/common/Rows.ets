/** Supply visible cells to ArkUI without creating a component for every result. */
export class Rows<T> implements IDataSource {
  private items: T[] = []
  private listeners: DataChangeListener[] = []

  totalCount(): number {
    return this.items.length
  }

  getData(index: number): T {
    return this.items[index]
  }

  replace(items: T[]): void {
    this.items = items
    this.listeners.forEach((listener: DataChangeListener) => listener.onDataReloaded())
  }

  registerDataChangeListener(listener: DataChangeListener): void {
    if (!this.listeners.includes(listener)) {
      this.listeners.push(listener)
    }
  }

  unregisterDataChangeListener(listener: DataChangeListener): void {
    const at = this.listeners.indexOf(listener)
    if (at >= 0) {
      this.listeners.splice(at, 1)
    }
  }
}
