(()=>{ let n=0; const d=new Date(1700000000000); for(let i=0;i<60000;i++) n+=d.getUTCFullYear()+d.getUTCMonth()+new Date(i*1e8).getUTCDate(); return n; })()
