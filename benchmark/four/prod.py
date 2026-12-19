from bench import *
next_mode(True)
try:
 with open('prod-build.log','w') as f:
  sp.run([nxt,'build'],cwd=D['n'],stdout=f,stderr=f,check=True,timeout=200)
 rows=[]
 for i in range(-1,6):
  for s in ('zgrn'[i%4:]+'zgrn'[:i%4]):
   result=api(s,i,production=True)
   if i>=0:rows.append(result)
  if i>=0:save('production',rows)
finally:next_mode(False)
