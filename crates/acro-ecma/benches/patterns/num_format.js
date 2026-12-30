(()=>{ let n=0; for(let i=0;i<60000;i++) n+=(i*1.5).toFixed(2).length+String(i/7).length; return n; })()
