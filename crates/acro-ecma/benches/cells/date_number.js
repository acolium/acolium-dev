(()=>{
let s=0;for(let i=0;i<20000;i++)s+=new Date(i*1000).getUTCSeconds()+(i/10).toFixed(1).length;return s;
})()
