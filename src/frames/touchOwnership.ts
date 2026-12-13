export function ownsHorizontalGesture(target: Element, boundary: HTMLElement): boolean {
  for (
    let element: Element | null = target;
    element && element !== boundary;
    element = element.parentElement
  ) {
    if (
      element.matches(
        "pre, .code-block, .prose-table-wrap, .user-image-strip, .composer-gallery, .composer-attachments, .ui-carousel",
      )
    )
      return true;
    if (element instanceof HTMLElement && element.scrollWidth > element.clientWidth + 1) {
      const overflow = getComputedStyle(element).overflowX;
      if (overflow === "auto" || overflow === "scroll") return true;
    }
  }
  return false;
}
