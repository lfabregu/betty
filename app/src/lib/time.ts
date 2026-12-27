import { i18n } from './i18n.svelte';

export const clock = (s: number | null) =>
  s ? new Date(s * 1000).toLocaleTimeString(i18n.lang, { hour: '2-digit', minute: '2-digit' }) : '';

export const dateTime = (s: number | null) =>
  s ? new Date(s * 1000).toLocaleString(i18n.lang, { dateStyle: 'medium', timeStyle: 'short' }) : '';

export const day = (s: number) => {
  const d = new Date(s * 1000);
  const year = d.getFullYear() === new Date().getFullYear() ? undefined : 'numeric';
  return d.toLocaleDateString(i18n.lang, { weekday: 'short', day: 'numeric', month: 'short', year });
};

/** Start of the shooting day of a file. A night shoot belongs to the day it
 *  began: the day turns at 5 am, not at midnight. */
export function shootingDay(s: number): number {
  const d = new Date(s * 1000);
  if (d.getHours() < 5) d.setDate(d.getDate() - 1);
  d.setHours(5, 0, 0, 0);
  return d.getTime() / 1000;
}
