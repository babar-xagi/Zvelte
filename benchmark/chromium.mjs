import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
if (existsSync('.browsers')) process.env.PLAYWRIGHT_BROWSERS_PATH ??= resolve('.browsers');
const {chromium} = await import('playwright');
export function launch() {
  const env = {...process.env};
  if (existsSync('.libs')) env.LD_LIBRARY_PATH = [resolve('.libs/usr/lib/x86_64-linux-gnu'),env.LD_LIBRARY_PATH].filter(Boolean).join(':');
  return chromium.launch({env});
}
