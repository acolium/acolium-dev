(()=>{ const s=JSON.stringify(Array.from({length:200},(_, i)=>({id:i,n:'name'+i,v:[i,i/2],f:i%2==0}))); let n=0; for(let i=0;i<80;i++) n+=JSON.parse(s)[i].id; return n; })()
