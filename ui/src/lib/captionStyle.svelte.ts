// SPDX-License-Identifier: MIT OR Apache-2.0
export const captionStyles = {
  tv: 'Apple TV',
  cinema: 'Cinema',
  warm: 'Soft Gold',
  contrast: 'High Contrast',
  rounded: 'Rounded',
  mono: 'Monospace',
};
export const sizes = {
  small: 'Small',
  medium: 'Medium',
  large: 'Large',
  xl: 'Extra large',
  xxl: 'Largest',
};
export const backgrounds = {
  auto: 'Match style',
  none: 'None',
  light: 'Light · 25%',
  dim: 'Dim · 50%',
  dark: 'Dark · 75%',
  solid: 'Solid black',
};
export type CaptionStyle = keyof typeof captionStyles;
function read<T extends string>(name: string, options: Record<T, string>, fallback: T): T {
  try {
    const id = localStorage.getItem('drift.caption' + name);
    if (id && Object.hasOwn(options, id)) return id as T;
  } catch {
    /* Use the default for this session. */
  }
  return fallback;
}
export const caption = $state({
  style: read('Style', captionStyles, 'tv'),
  size: read('Size', sizes, 'medium'),
  background: read('Background', backgrounds, 'auto'),
});
export function setCaption(key: keyof typeof caption, value: string) {
  const options = { style: captionStyles, size: sizes, background: backgrounds };
  if (!Object.hasOwn(options[key], value)) return;
  Object.assign(caption, { [key]: value });
  try {
    localStorage.setItem('drift.caption' + key.charAt(0).toUpperCase() + key.slice(1), value);
  } catch {
    window.dispatchEvent(new Event('drift-storage-error'));
  }
}
export const styleIds = Object.keys(captionStyles) as CaptionStyle[];
