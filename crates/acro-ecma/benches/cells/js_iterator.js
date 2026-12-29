(()=>{
let s=0;const it={i:0,[Symbol.iterator](){return this},next(){return {value:this.i,done:this.i++>=50000}}};for(const n of it)s+=n;return s;
})()
