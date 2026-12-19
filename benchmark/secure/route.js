import {DatabaseSync} from 'node:sqlite';
import {timingSafeEqual} from 'node:crypto';
import {readFileSync} from 'node:fs';

export const runtime='nodejs';
let database, statements, credentials;
function init(){
  if(database) return;
  database=new DatabaseSync(process.env.ORDERS_DB);
  database.exec('PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000; PRAGMA synchronous=FULL');
  const sql=s=>database.prepare(s);
  statements={
    create:sql("INSERT INTO orders VALUES(?,?,?,'open',1)"),
    item:sql('INSERT INTO items SELECT ?,?,id,?,price FROM products WHERE id=?'),
    audit:sql('INSERT INTO audit(owner,oid,action,version) VALUES(?,?,?,?)'),
    get:sql('SELECT o.id,c.name,o.status,o.version,SUM(i.qty*i.price) AS cents FROM orders o JOIN customers c ON c.id=o.customer JOIN items i ON i.owner=o.owner AND i.oid=o.id WHERE o.owner=? AND o.id=? GROUP BY o.owner,o.id'),
    list:sql('SELECT o.id,c.name,o.status,o.version,(SELECT SUM(qty*price) FROM items WHERE owner=o.owner AND oid=o.id) AS cents FROM orders o JOIN customers c ON c.id=o.customer WHERE o.owner=? AND o.status=? AND o.id<? ORDER BY o.id DESC LIMIT ?'),
    update:sql("UPDATE orders SET status=?,version=version+1 WHERE owner=? AND id=? AND version=? AND status='open'"),
    delete:sql('DELETE FROM orders WHERE owner=? AND id=? AND version=?')
  };
}
const integer=(n,max=2147483647)=>Number.isInteger(n)&&n>0&&n<=max;
function execute(owner,method,[id,v,x]){
  const q=statements, invalid={error:'invalid'}, conflict={error:'conflict'};
  if(method==='list_orders'){
    if(!['open','paid','cancelled'].includes(id)||!integer(v,2147483648)||!integer(x,50))return invalid;
    return q.list.all(owner,id,v,x);
  }
  if(!integer(id))return invalid;
  if(method==='get_order')return q.get.get(owner,id)??{error:'not_found'};
  if(!integer(v))return invalid;
  if(method==='create_order'&&(!integer(v,1000)||!Array.isArray(x)||!x.length||x.length>20||!x.every(pair=>Array.isArray(pair)&&pair.length===2&&pair.every(n=>integer(n,100)))))return invalid;
  if(method==='update_order'&&!['paid','cancelled'].includes(x))return invalid;
  const action=method.split('_')[0];
  database.exec('BEGIN IMMEDIATE');
  try{
    let version=v;
    if(method==='create_order'){
      q.create.run(owner,id,v);
      for(const [sku,qty] of x){
        if(!q.item.run(owner,id,qty,sku).changes){database.exec('ROLLBACK');return conflict}
      }
      version=1;
    }else if(method==='update_order'){
      if(!q.update.run(x,owner,id,v).changes){database.exec('ROLLBACK');return conflict}
      version++;
    }else if(method==='delete_order'){
      if(!q.delete.run(owner,id,v).changes){database.exec('ROLLBACK');return conflict}
    }else{database.exec('ROLLBACK');return invalid}
    q.audit.run(owner,id,action,version);
    database.exec('COMMIT');
    return {id,version};
  }catch(e){
    database.exec('ROLLBACK');
    if((e.errcode&255)===19)return conflict;
    throw e;
  }
}
// All clients use a single loopback IP. Keep the same token bucket as the other two hosts.
let tokens=0,last=0;
export async function POST(request){
  const now=performance.now()/1000, rate=Number(process.env.ORDERS_RATE);
  tokens=last?Math.min(rate,tokens+(now-last)*rate):rate; last=now;
  if(tokens<1)return Response.json({error:'limited'},{status:429,headers:{'Retry-After':'1'}});
  tokens--;
  credentials??=readFileSync(process.env.ORDERS_AUTH,'utf8').trim().split('\n').map(s=>s.split(':'));
  const key=Buffer.from(request.headers.get('authorization')??'');
  let user;
  for(const [name,k] of credentials){
    const check=Buffer.from('Bearer '+k);
    if(check.length===key.length&&timingSafeEqual(check,key))user=name;
  }
  if(!user)return Response.json({error:'unauthorized'},{status:401});
  const {method,params}=await request.json();
  if(!['create_order','get_order','update_order','delete_order','list_orders'].includes(method)||!Array.isArray(params))return Response.json({error:'invalid'},{status:400});
  init();
  return Response.json({result:execute(user,method,params)});
}
