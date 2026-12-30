(()=>{ let n=0; for(let i=0;i<20000;i++) n+=decodeURIComponent(encodeURIComponent('a b&c=é/'+i)).length; return n; })()
