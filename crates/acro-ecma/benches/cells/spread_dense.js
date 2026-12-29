(()=>{
const a=[1,2,3,4,5,6,7,8]; let s=0; for(let i=0;i<40000;i++){const b=[0,...a,i];s+=b[8]+b[9];}return s;
})()
