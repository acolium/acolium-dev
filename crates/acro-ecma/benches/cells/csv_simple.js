(()=>{
const text='1,2,3\n'.repeat(20000); let s=0;for(const line of text.split('\n'))if(line)s+=Number(line.split(',')[2]);return s;
})()
