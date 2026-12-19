const dbKeys=['z','r','n'];
const dbRuns=secure.soak;
const operations=[
  ['create','Create','Order + 3 items + audit'],
  ['read','Read','Customer join + total'],
  ['update','Update','Status + version + audit'],
  ['readPaid','Read again','Paid status + total'],
  ['listPaid','List paid','20 orders + totals'],
  ['delete','Delete','Cascade + audit'],
  ['missing','Verify delete','Missing order check'],
  ['listOpen','List open','20 orders + totals']
];
const dbName=s=>'<span class="fw '+s+'">'+labels[s]+'</span>';
const legend=()=>'<div class="dbLegend">'+dbKeys.map(dbName).join('')+'</div>';
const decimals=x=>x.toLocaleString('en-US',{minimumFractionDigits:2,maximumFractionDigits:2});
function chartLines(id,series,yUnit,yTitle,ticks){
  const box=document.getElementById(id);
  const max=Math.max(...dbKeys.flatMap(s=>series[s].map(pair=>pair[1])));
  const step=Math.pow(10,Math.floor(Math.log10(max || 1))-1);
  const high=Math.ceil(max/step/4)*step*4;
  const px=t=>48+438*t/10,py=v=>189-157*v/high;
  let out='<svg viewBox="0 0 508 226" role="img" aria-label="'+yTitle+'"><text x="5" y="15">'+yUnit+'</text>';
  for(let j=0;j<=4;j++){
    const n=high*j/4,y=py(n);
    out+='<path d="M48 '+y+' H489" stroke="#dce5e3"/><text text-anchor="end" x="40" y="'+(y+4)+'">'+fmt(n)+'</text>';
  }
  for(let j=0;j<=10;j+=ticks){
    out+='<text x="'+px(j)+'" y="212" text-anchor="middle">'+j+'</text>';
  }
  out+='<text x="5" y="212">Min</text>';
  for(const s of dbKeys){
    const a=series[s];
    out+='<g class="'+s+'" style="color:var(--c)"><polyline fill="none" stroke="currentColor" stroke-linejoin="round" stroke-linecap="round" stroke-width="2.5" points="'+a.map(([t,v])=>px(t)+','+py(v)).join(' ')+'"/>';
    for(const [t,v] of a)out+='<circle r="'+(a.length>12?2.6:4.2)+'" cx="'+px(t)+'" cy="'+py(v)+'" stroke="white" stroke-width="1" fill="currentColor"><title>'+labels[s]+' · '+fmt(t)+' min · '+fmt(v)+' '+yUnit+'</title></circle>';
    out+='</g>';
  }
  box.innerHTML=out+'</svg>'+legend();
}
function drawDatabase(key){
  for(const b of document.querySelectorAll('[data-db]'))b.setAttribute('aria-pressed',String(b.dataset.db===key));
  const title=key.toUpperCase();
  const suffix={p50:'Aadhi requests is waqt tak complete ho gayin.',p95:'95% requests is waqt tak complete ho gayin.',p99:'99% requests is waqt tak complete ho gayin.'}[key];
  document.getElementById('dbCaption').textContent=title+' · '+suffix+' Chhoti value behtar hai.';
  const a=dbKeys.map(s=>dbRuns[s].summary[key]);
  const max=Math.max(...a);
  document.getElementById('dbBars').innerHTML=dbKeys.map((s,i)=>'<div class="result '+s+'">'+dbName(s)+'<span class="track"><i class="fill" style="width:'+100*a[i]/max+'%"></i></span><strong>'+decimals(a[i])+' ms</strong></div>').join('');
  document.getElementById('dbLatencyTitle').textContent=title+' · har minute ka response time';
  chartLines('dbLatency',Object.fromEntries(dbKeys.map(s=>[s,dbRuns[s].minutes.map((m,i)=>[i+1,m[key]])])),'ms',title+' latency for each minute',1);
  const rows=operations.map(([op,name,task])=>{
    const vals=dbKeys.map(s=>dbRuns[s].byOp[op][key]);
    return '<tr><th>'+name+'</th><td>'+task+'</td>'+vals.map((v,i)=>'<td class="'+dbKeys[i]+'"><div class="dbCell"><i style="width:'+v/Math.max(...vals)*100+'%"></i><b>'+decimals(v)+'</b></div></td>').join('')+'</tr>';
  });
  document.getElementById('opTable').innerHTML=rows.join('');
  document.getElementById('opTitle').textContent=title+' · har operation ke liye milliseconds';
}
for(const b of document.querySelectorAll('[data-db]'))b.onclick=()=>drawDatabase(b.dataset.db);
drawDatabase('p95');
chartLines('dbMemory',Object.fromEntries(dbKeys.map(s=>[s,dbRuns[s].memory.map(([t,v])=>[Math.min(10,Math.max(0,t/60)),v])])),'MiB','Process group PSS across 10 minutes',1);
