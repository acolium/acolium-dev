(()=>{
const m=new Map([[1,0],[2,0],[3,0]]);const it=m.keys();let s=it.next().value;m.delete(2);m.set(2,1);for(const k of it)s=s*10+k;return s;
})()
