(()=>{ let n=0; for(let i=0;i<50000;i++) n+=Object.keys(Object.freeze({a:i,b:2,c:3})).length; return n; })()
