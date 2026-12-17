import { i18n } from './i18n.svelte';

export const clock = (s: number | null) =>
  s ? new Date(s * 1000).toLocaleTimeString(i18n.lang, { hour: '2-digit', minute: '2-digit' }) : '';

export const dateTime = (s: number | null) =>
  s ? new Date(s * 1000).toLocaleString(i18n.lang, { dateStyle: 'medium', timeStyle: 'short' }) : '';

export const day = (s: number) =>
  new Date(s * 1000).toLocaleDateString(i18n.lang, { weekday: 'short', day: 'numeric', month: 'short' });
