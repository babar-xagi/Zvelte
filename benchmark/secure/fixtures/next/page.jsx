"use client";
import {useState} from "react";
export default function Page(){
 const [count,setCount]=useState(0);
 const [rows,setRows]=useState([]);
 return <main style={{font:"16px/20px Arial,sans-serif",width:680,margin:20}}>
 <h1>List Lab</h1>
 <button id="inc" onClick={()=>setCount(count+1)}>Increment</button>
 <output id="value">{count}</output>
 <button id="make" onClick={()=>setRows(Array.from({length:1000},(_,i)=>i))}>Create</button>
 <button id="reverse" onClick={()=>setRows(rows.slice().reverse())}>Reverse</button>
 <button id="append" onClick={()=>setRows(rows.concat(rows.length))}>Append</button>
 <button id="clear" onClick={()=>setRows([])}>Clear</button>
 <div id="list">{rows.map(row=><div className="entry" key={row} style={{height:20}}>Row {row}</div>)}</div>
 </main>
}
