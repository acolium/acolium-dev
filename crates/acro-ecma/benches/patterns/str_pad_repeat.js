(()=>{ let n=0; for(let i=0;i<80000;i++) n+=String(i).padStart(8,'0').length+'ab'.repeat(3).length; return n; })()
