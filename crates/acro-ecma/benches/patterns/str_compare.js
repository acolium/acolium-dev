(()=>{ const w=['pear','apple','fig','plum','kiwi','lime','date','peach']; let n=0; for(let i=0;i<8000;i++) n+=[...w].sort()[0].length; return n; })()
