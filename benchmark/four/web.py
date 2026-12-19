from bench import *
with open('socket.log','w') as log:
 p=sp.Popen([rx,'run','--backend-only','--backend-port','4712','--backend-host','127.0.0.1'],cwd=D['r'],start_new_session=True,stdout=log,stderr=log)
 try:
  for _ in range(180):
   if p.poll()!=None:raise Exception('Reflex backend stopped')
   try:call('r',0);break
   except OSError:time.sleep(.08)
  else:raise Exception('backend timeout')
  sp.run(['node','browser.mjs',*sys.argv[1:]],check=True)
 finally:
  if p.poll() is None:os.killpg(p.pid,signal.SIGTERM)
  p.wait(timeout=12)
