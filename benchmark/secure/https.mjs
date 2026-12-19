import next from 'next';
import {createServer} from 'node:https';
import {readFileSync} from 'node:fs';
const hostname='127.0.0.1',port=Number(process.env.ORDERS_PORT);
const app=next({dev:false,hostname,port});
await app.prepare();
const server=createServer({cert:readFileSync(process.env.ORDERS_CERT),key:readFileSync(process.env.ORDERS_KEY)},app.getRequestHandler());
server.keepAliveTimeout=65000;
server.listen(port,hostname);
