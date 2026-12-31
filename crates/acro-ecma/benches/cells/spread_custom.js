(()=>{
let n=0;const a=[1,2,3];a[Symbol.iterator]=function*(){n++;yield 8;};return [...a][0]+n;
})()
