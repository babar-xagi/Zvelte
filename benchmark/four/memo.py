from bench import *
page=D['n']/'app/page.jsx'
original=page.read_text()
start=original.index('<div id="list">')
end=original.index('</main>',start)
markup=original[start:end].strip()
changed=(original[:start]+'<Rows rows={rows}/>\n '+original[end:]).replace('import {useState}', 'import {useState,memo}')+'\nconst Rows=memo(function Rows({rows}){return '+markup+'});\n'
normal=out['n']
backup=base/'plain-out'
assert normal.is_dir() and not backup.exists()
normal.rename(backup)
try:
 page.write_text(changed)
 Path('memo.jsx').write_text(changed)
 build('n','memo')
 if (base/'memo-out').exists():shutil.rmtree(base/'memo-out')
 normal.rename(base/'memo-out')
finally:
 page.write_text(original)
 if not normal.exists():backup.rename(normal)
sp.run(['node','browser.mjs','nm','6','memo.json'],check=True)
