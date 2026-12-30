(()=>{ const mk=()=>{let c=0; return {inc:()=>++c,get:()=>c}}; const m=mk(); for(let i=0;i<300000;i++) m.inc(); return m.get(); })()
