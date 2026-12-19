from bench import *
rows=[]
for i in range(-1,6):
 for workers in ([1,4] if i%2==0 else [4,1]):
  for side in ('zg' if i%2==0 else 'gz'):
   result=api(side,i,production=True,workers=workers)
   if i>=0:rows.append(dict(result,workers=workers))
 if i>=0:save('scaling',rows)
