(()=>{ const o={a:[1,2,{b:'x\n'}],c:null,d:{e:{f:1.5}}}; let n=0; for(let i=0;i<20000;i++) n+=JSON.stringify(o,null,2).length; return n; })()
