/** Props for {@link TypeDot}. */
export interface TypeDotProps {
  /** The type's colour; `null` or `undefined` for the neutral dot. */
  color?: string | null;
}

/** The small colour dot that stands for an item type in the command list, the type picker and the type chip. Decorative: the label beside it names the type. */
export function TypeDot(props: TypeDotProps) {
  return <span class="type-dot" style={props.color ? { background: props.color } : undefined} aria-hidden="true" />;
}
