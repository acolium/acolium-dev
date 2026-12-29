(()=>{
const m=new Map();let s=0;for(let i=0;i<100000;i++){m.set(i,i);if(i>=128)s+=m.delete(i-128);}return s+m.size;
})()
