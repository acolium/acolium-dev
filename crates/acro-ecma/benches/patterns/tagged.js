(()=>{ const t=(s,...v)=>s.raw.length+v.length; let n=0; for(let i=0;i<100000;i++) n+=t`a${i}b${1}c`; return n; })()
