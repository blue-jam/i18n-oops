// A ref callback for the element that takes over when the focused control disappears.
export function focusOnMount(element: HTMLElement | null) {
  element?.focus();
}
