'use strict';
const {db,env,metrics:v,labels,names}=DATA;
const ids=['z','g','r','n'];
const el=id=>document.getElementById(id);
const pct=(a,p=.5)=>{
 const x=[...a].sort((a,b)=>a-b),i=(x.length-1)*p;
 return x[Math.floor(i)]+(x[Math.ceil(i)]-x[Math.floor(i)])*(i%1);
};
const med=(k,s)=>pct(v[k][s]);
const num=(v,d=2)=>v.toLocaleString("en-US",{maximumFractionDigits:d,minimumFractionDigits:d});
const fmt=(x,unit)=>num(x,['rows','files','flag','calls'].includes(unit)?0:x>=100?1:x<1?3:2);
const mark=s=>'<span class="names" style="--ink:var(--'+s+')"><i class="dot"></i>'+names[s]+'</span>';
const legend=ids.map(mark).join('');
const sum=xs=>xs.reduce((a,b)=>a+b,0);
const total=k=>sum(ids.map(s=>sum(v[k][s])));
const best=(k,higher=false)=>ids.reduce((a,b)=>(med(k,b)-med(k,a))*(higher?1:-1)>0?b:a);
const join=(k,unit,d=2)=>ids.map(s=>names[s]+' '+num(med(k,s),d)+' '+unit).join(', ');
const wins=(k,higher=false)=>names[best(k,higher)];
const show=(id,html)=>el(id).innerHTML=html;
function table(head,rows){
 return '<div class="scroll" tabindex="0"><table><thead><tr>'+head.map(h=>'<th>'+h+'</th>').join('')+'</tr></thead><tbody>'+rows.map(r=>'<tr>'+r.map((c,i)=>i?'<td>'+c+'</td>':'<th scope="row">'+c+'</th>').join('')+'</tr>').join('')+'</tbody></table></div>';
}
function buttons(id,run){
 const items=[...el(id).querySelectorAll('button')];
 for(const b of items)b.onclick=()=>{
   items.forEach(t=>t.setAttribute('aria-pressed',String(t===b)));
   run(b.textContent.toLowerCase());
 };
}
function chart(k,q=.5,title='',caption=''){
 const [section,label,unit]=labels[k];
 const group=Object.keys(v[k]);
 const higher=k.includes('rate')||k.endsWith('rps');
 const max=Math.max(1e-6,...group.map(s=>pct(v[k][s],.9)));
 const isSingle=v[k][group[0]].length===1;
 const pos=x=>(x/max*100).toFixed(3)+'%';
 const heading=title||((k.startsWith('w1_')||k.startsWith('w4_'))?section+' · ':'')+label;
 return '<figure data-key="'+k+'"><div class="figtop"><strong>'+heading+'</strong><span>'+unit+' · '+(higher?'higher ↑':'lower ↓')+'</span></div>'+group.map(s=>{
  const a=v[k][s],x=pct(a,q),lo=pct(a,.1),hi=pct(a,.9);
  const range=isSingle?'':'<i class="range" style="left:'+pos(lo)+';width:'+pos(hi-lo)+'"></i>';
  return '<div class="bar" style="--ink:var(--'+s+')" title="'+names[s]+' · n='+a.length+' · P10–P90 '+fmt(lo,unit)+'–'+fmt(hi,unit)+' '+unit+'">'+mark(s)+'<div class="track"><i class="fill" style="width:'+pos(x)+'"></i>'+range+'</div><b>'+fmt(x,unit)+'</b></div>';
 }).join('')+'<small>'+(caption||(k.startsWith("peak")?'Median · 3 runs':(q===.5?'Median':'P90')+' · '+v[k][group[0]].length+' runs per version')+(isSingle?'':' · range P10–P90'))+'</small></figure>';
}
function lineChart(target,title,unit,get,foot){
 const series=ids.map(s=>get(db.soak[s]));
 const top=Math.max(...series.flat().map(t=>t[1]));
 const step=Math.pow(10,Math.floor(Math.log10(top/4)));
 const max=Math.ceil(top/(4*step))*4*step;
 const x=t=>44+431*Math.max(0,Math.min(10,t))/10, y=t=>162-142*t/max;
 const grid=Array.from({length:5},(_,i)=>{
   const a=i*max/4;
   return '<path d="M44 '+y(a)+'H475" stroke="#dae4e7"/><text x="36" text-anchor="end" y="'+(y(a)+4)+'">'+num(a,step<1?1:0)+'</text>';
 }).join('');
 const ticks=[0,2,4,6,8,10].map(t=>'<text x="'+x(t)+'" y="184" text-anchor="middle">'+t+'</text>').join('');
 const lines=series.map((points,i)=>{
   const s=ids[i];
   return '<g style="color:var(--'+s+')"><polyline fill="none" stroke="currentColor" stroke-width="2.5" points="'+points.map(([a,b])=>x(a)+','+y(b)).join(' ')+'"/>'+points.map(([a,b])=>'<circle cx="'+x(a)+'" cy="'+y(b)+'" r="'+(points.length===10?3.7:2.3)+'" fill="currentColor" stroke="white" stroke-width=".8"><title>'+names[s]+' · '+num(Math.max(0,a),1)+' min · '+num(b)+' '+unit+'</title></circle>').join('')+'</g>';
 }).join('');
 show(target,'<div class="figtop"><strong>'+title+'</strong><span>'+unit+' · time in min</span></div><svg class="plot" viewBox="0 0 498 195" role="img" aria-label="'+title+'">'+grid+ticks+lines+'</svg><div class="mini">'+legend+'</div><p class="small">'+foot+'</p>');
}
function steady(q){
 const key='soak_'+q;
 show('steady',chart(key,.5,q.toUpperCase()+' · HTTPS response',q.slice(1)+'% requests is waqt tak poori hui. Har app ki 38,400 requests ka ek percentile hai.'));
 lineChart('trend','Har minute ka '+q.toUpperCase(),'ms',r=>r.minutes.map((m,i)=>[i+1,m[q]]),'Har point 3,840 calls ka hai. X-axis par 10 minute hain.');
 const ops=['Create + 3 items','Read + join','Update + audit','Read paid','List paid × 20','Delete + audit','Verify missing','List open × 20'];
 show('ops',table(['Operation · '+q.toUpperCase()+' (ms)',...ids.map(mark)],Object.keys(db.soak.z.byOp).map((op,i)=>[ops[i],...ids.map(s=>num(db.soak[s].byOp[op][q],3))])));
}
function plotAll(q){
 for(const node of document.querySelectorAll('[data-plots]')){
  node.innerHTML=node.dataset.plots.split(' ').map(k=>chart(k,k.startsWith('peak') ? .5 : q)).join('');
 }
}
el('date').textContent=db.soak.z.start.slice(0,10)+'  /  UTC';
show('legend',legend);
show('score','<div class="scoreLine"><span>Framework</span><span>10 min · P95</span><span>12s · req/s</span></div>'+ids.map(s=>'<div class="scoreLine">'+mark(s)+['soak_p95','peak_rps'].map((k,i)=>'<span class="'+(best(k,i===1)===s?'best':'')+'">'+num(med(k,s),i?1:2)+(i?'':' ms')+'</span>').join('')+'</div>').join('')+'<small>P95 mein kam waqt behtar hai. Req/s mein zyada behtar hai. Dono tests alag chalay.</small>');
show('kpis',[[num(total('soak_total'),0),'HTTPS calls'],[num(total('soak_errors'),0),'Failed checks'],[ids.filter(s=>db.soak[s].db.ok).length+'/4','Database checks passed'],['8 × 4','Concurrent clients']].map(([value,desc])=>'<div><b>'+value+'</b><span>'+desc+'</span></div>').join(''));
buttons('percentile',steady);steady('p95');
lineChart('memory','Server memory · PSS','MiB',r=>r.memory.map(([a,b])=>[a/60,b]),'Taqreeban har 15 second par worker processes samet memory sample liya.');
show('peakmem',chart('soak_peakPss',.5,'Peak sampled memory','Poore run ka sab se bara PSS sample. Kam memory ka matlab hamesha kam latency nahi hota.'));
show('soakTable',table(['Framework','P50 · ms','P95 · ms','P99 · ms','Max · ms','Start delay P99 · ms','Peak MiB','Errors'],ids.map(s=>[mark(s),...['p50','p95','p99','max','scheduleP99','peakPss','errors'].map(k=>num(med('soak_'+k,s),k==='errors'?0:2))])));
const gap=Math.abs(med('soak_p95','z')-med('soak_p95','g'));
el('verdict').textContent='Is run mein sab se kam P95 '+wins('soak_p95')+' ka aur sab se kam peak memory '+wins('soak_peakPss')+' ki thi. Rust aur Zig ke P95 ka farq '+num(gap,3)+' ms tha. Ye ek shared-machine run hai. Dobara test karne par farq badal sakta hai.';
show('rounds',table(['Framework','Round 1 · req/s','Round 2','Round 3','Median · req/s','Total calls','Errors'],ids.map(s=>[mark(s),...v.peak_rps[s].map(x=>num(x,1)),num(med('peak_rps',s),1),num(sum(v.peak_total[s]),0),num(sum(v.peak_errors[s]),0)])));
const overlaps=Math.min(...'zg'.split('').map(s=>Math.max(...v.peak_rps[s])))>=Math.max(...'zg'.split('').map(s=>Math.min(...v.peak_rps[s])));
el('burstText').textContent='Sab se zyada median throughput '+wins('peak_rps',true)+' ka tha. Sab se kam median P99 '+wins('peak_p99')+' ka tha. '+(overlaps?'Rust aur Zig ke observed throughput ranges overlap karte hain. ':'')+'In runs ka rate 10 minute ki guaranteed capacity nahi hai.';
const rangeOverlaps=k=>Math.min(...['z','g'].map(s=>pct(v[k][s],.9)))>=Math.max(...['z','g'].map(s=>pct(v[k][s],.1)));
el('clientResult').textContent='List reverse karne ka median waqt Rust Zvelte mein '+num(med('reverse','z'))+' ms aur Zig Zvelte mein '+num(med('reverse','g'))+' ms tha. '+(rangeOverlaps('reverse')?'Dono ki P10–P90 ranges overlap karti hain. ':'')+'Dono ka browser runtime JavaScript mein hai. Generated code aur page ka size farq daal sakte hain.';
el('reuse').textContent='List reverse karne ke baad purane DOM nodes ka minimum reuse har app mein check hua. '+ids.map(s=>names[s]+' '+Math.min(...v.reverseKept[s])+'/1,000').join(', ')+'. Pehla button test ke end tak '+ids.map(s=>names[s]+' '+sum(v.retained[s])+'/9').join(', ')+' sessions mein wahi raha.';
el('apiResult').textContent='8 clients ke saath production mein sab se zyada median throughput '+wins('prod_rate8',true)+' ka tha. '+(rangeOverlaps('prod_rate8')?'Rust aur Zig ki P10–P90 ranges overlap karti hain. ':'')+'Yahan har request par naya connection bana. HTTPS orders test mein connections reuse hue, is liye dono ke req/s ka seedha muqabla theek nahi hai.';
buttons('aggregate',q=>plotAll(q==='p90' ? .9 : .5));plotAll(.5);
el('spec').textContent=[env.os,'WSL2',env.cpu,env.threads+' logical CPUs',env.memory+' GiB RAM',env.rust,'Zig '+env.zig,'Node '+env.node,env.python,'Reflex '+env.reflex,'Next.js '+env.next,'React '+env.react,'Chromium '+DATA.browser].join(' · ');
el('revision').textContent='Final HTTPS, browser aur JSON tests ek hi Rust release aur ek hi Zig release par hue. Binary hashes raw JSON mein hain.';
if(DATA.first){
 el('repeat').hidden=false;
 const start=DATA.first;
 const firstRate=s=>pct([0,1,2].map(i=>start['peak'+i][s].summary.rps));
 const earlier=ids.reduce((a,b)=>firstRate(a)>firstRate(b)?a:b);
 const latest=best('peak_rps',true);
 el('consistency').textContent='Pehle test mein '+names[earlier]+' ka median throughput sab se zyada tha. Final run mein '+names[latest]+' aage tha. '+(earlier===latest?'':'Ranking badli, is liye in chhote tests se kisi ek ko hamesha tez kehna mushkil hai.');
 show('comparison',table(['Framework','Pehla P95 · ms','Final P95 · ms','Pehla req/s','Final req/s','Pehli errors','Final errors'],ids.map(s=>[
   mark(s),num(start.soak[s].summary.p95),num(med('soak_p95',s)),num(firstRate(s),1),num(med('peak_rps',s),1),
   num(start.soak[s].summary.errors,0),num(med('soak_errors',s),0)
 ])));
}
const all=Object.entries(labels).map(([k,[phase,label,unit]])=>[phase+' · '+label,unit,...[...ids,'m'].map(s=>v[k][s]?fmt(med(k,s),unit):'—')]);
show('everything',table(['Test','Unit',...ids.map(mark),mark('m')],all));
for(const btn of document.querySelectorAll('[data-file]'))btn.onclick=()=>{
 const k=btn.dataset.file,bytes=Uint8Array.from(atob(DATA.files[k]),c=>c.charCodeAt(0));
 const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([bytes]));
 a.download='zvelte-four-'+({csv:'summary.csv',json:'samples.json',zip:'source.zip',timings:'timings.zip'})[k];
 document.body.append(a);a.click();a.remove();setTimeout(()=>URL.revokeObjectURL(a.href),30000);
};
el('print').onclick=()=>window.print();
let collapsed=[];
window.addEventListener('beforeprint',()=>{collapsed=[...document.querySelectorAll('details:not([open])')];collapsed.forEach(x=>x.open=true)});
window.addEventListener('afterprint',()=>collapsed.forEach(x=>x.open=false));
