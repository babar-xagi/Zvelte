function __py_add(a,b){return Array.isArray(a)?a.concat(b):a+b;}
function __py_clear(x){if(Array.isArray(x)){x.length=0;return;}for(const k of Object.keys(x))delete x[k];}
function __py_cmp(a,b){return a<b?-1:a>b?1:0;}
function __py_count(rows,key,expected){let n=0;for(const row of rows)if(__py_truth(row[key])===expected)++n;return n;}
function __py_get(o,k,d=null){return Object.prototype.hasOwnProperty.call(o,k)?o[k]:d;}
function __py_has(x,v){return typeof x==='string'||Array.isArray(x)?x.includes(v):Object.prototype.hasOwnProperty.call(x,v);}
function __py_index(a,i){return i<0&&(Array.isArray(a)||typeof a==='string')?a.at(i):a[i];}
function __py_len(x){return typeof x==='string'?Array.from(x).length:Array.isArray(x)?x.length:Object.keys(x).length;}
function __py_mod(a,b){if(!b)throw Error('modulo by zero');return ((a%b)+b)%b;}
function __py_mul(a,b){if(typeof a==='number'&&typeof b!=='number')return __py_mul(b,a);if(typeof a==='string')return a.repeat(Math.max(0,b));if(Array.isArray(a))return Array(Math.max(0,b)).fill(a).flat();return a*b;}
function __py_range(a,b,d=1){if(b===undefined){b=a;a=0;}if(!d)throw Error('range step cannot be zero');return Array.from({length:Math.max(0,Math.ceil((b-a)/d))},(_,i)=>a+i*d);}
function __py_remove(a,v){const i=a.indexOf(v);if(i<0)throw Error('value not in list');a.splice(i,1);}
function __py_str(x){return x===null?'None':x===true?'True':x===false?'False':String(x);}
function __py_truth(x){return Array.isArray(x)?x.length!==0:x&&x.constructor===Object?Object.keys(x).length!==0:!!x;}
