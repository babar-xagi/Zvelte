import {resolve} from "node:path";
import {existsSync} from "node:fs";
if(existsSync('../../.browsers')) process.env.PLAYWRIGHT_BROWSERS_PATH=resolve('../../.browsers');
if(existsSync('../../.libs')) process.env.LD_LIBRARY_PATH=resolve('../../.libs/usr/lib/x86_64-linux-gnu')+':'+(process.env.LD_LIBRARY_PATH||'');
export async function launch(){
 const {chromium}=await import('playwright');
 return chromium.launch({env:process.env});
}
