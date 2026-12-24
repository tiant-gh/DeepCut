// SPDX-License-Identifier: MIT OR Apache-2.0
// For labels only. Native authentication and file access are always decided in Rust.
export const windows = typeof navigator !== 'undefined' && navigator.platform.startsWith('Win');
export const verification = windows ? 'Windows Hello' : 'Touch ID';
export const shortcut = windows ? 'Ctrl+' : '⌘';
