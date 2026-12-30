(()=>{ let n=0; for(let i=0;i<30000;i++) n+=new Date('2024-05-0'+(1+i%9)+'T10:00:00Z').getTime()%7; return n; })()
