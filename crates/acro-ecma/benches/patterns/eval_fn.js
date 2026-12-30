(()=>{ let n=0; for(let i=0;i<3000;i++) n+=new Function('a','return a+'+i)(1); return n; })()
